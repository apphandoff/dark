use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::Write,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::null,
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    UI::Input::KeyboardAndMouse::*,
};

const CONTROL_LEN: usize = 65;

pub fn source(path: &str) -> Option<u32> {
    use windows_sys::Win32::Devices::Properties::*;
    let path = path.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut id = [0u16; 512];
    let (mut kind, mut size, mut node, mut parent) = (0, 1024, 0, 0);
    unsafe {
        if CM_Get_Device_Interface_PropertyW(
            path.as_ptr(),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            id.as_mut_ptr().cast(),
            &mut size,
            0,
        ) != CR_SUCCESS
            || CM_Locate_DevNodeW(&mut node, id.as_ptr(), 0) != CR_SUCCESS
            || CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS
        {
            return None;
        }
        size = 1024;
        if CM_Get_DevNode_PropertyW(
            parent,
            &DEVPKEY_Device_Service,
            &mut kind,
            id.as_mut_ptr().cast(),
            &mut size,
            0,
        ) != CR_SUCCESS
        {
            return None;
        }
        String::from_utf16_lossy(&id[..size as usize / 2])
            .trim_end_matches('\0')
            .eq_ignore_ascii_case("vmulti")
            .then_some(parent)
    }
}

pub struct Device {
    pub parent: u32,
    file: File,
    absolute: u8,
    pub has_keyboard: bool,
}

impl Device {
    pub fn open() -> Result<Option<Self>> {
        let class = &GUID_DEVINTERFACE_HID;
        let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let mut len = 0;
        let status = unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, class, null(), flags) };
        ensure!(status == CR_SUCCESS, "HID list size failed: {status}");
        let mut names = vec![0; len as usize];
        let status =
            unsafe { CM_Get_Device_Interface_ListW(class, null(), names.as_mut_ptr(), len, flags) };
        ensure!(status == CR_SUCCESS, "HID enumeration failed: {status}");
        let mut control = None;
        let mut selected = None;
        let mut absolute = 0;

        let mut has_keyboard = false;
        for path in names.split(|&c| c == 0) {
            let path = String::from_utf16_lossy(path);
            if !path.to_ascii_uppercase().contains("HID#VID_00FF&PID_BACC") {
                continue;
            }
            let Some(parent) = source(&path) else {
                continue;
            };
            if *selected.get_or_insert(parent) != parent {
                continue;
            }
            let Ok(file) = File::options().access_mode(0).open(&path) else {
                continue;
            };
            let mut data = 0;
            let mut caps = HIDP_CAPS::default();
            unsafe {
                if !HidD_GetPreparsedData(file.as_raw_handle(), &mut data) {
                    continue;
                }
                let status = HidP_GetCaps(data, &mut caps);
                let mut count = caps.NumberInputButtonCaps;
                let mut buttons = vec![HIDP_BUTTON_CAPS::default(); count as usize];
                let report = if count > 0
                    && HidP_GetButtonCaps(HidP_Input, buttons.as_mut_ptr(), &mut count, data)
                        == HIDP_STATUS_SUCCESS
                {
                    buttons[0].ReportID
                } else {
                    0
                };
                HidD_FreePreparsedData(data);
                if status != HIDP_STATUS_SUCCESS {
                    continue;
                }
                match (
                    caps.UsagePage,
                    caps.Usage,
                    report,
                    caps.InputReportByteLength,
                ) {
                    (0xff00, 1, _, 65) if caps.OutputReportByteLength as usize == CONTROL_LEN => {
                        ensure!(control.is_none(), "Multiple VMulti controllers");
                        control = Some(path);
                    }
                    (1, 2, 3, 7) | (1, 2, 9, 8) => absolute = report,

                    (1, 6, 7, 9) => has_keyboard = true,
                    _ => {}
                }
            }
        }
        let Some(path) = control else { return Ok(None) };
        ensure!(absolute != 0, "Incompatible VMulti mouse reports");
        let file = File::options()
            .read(true)
            .write(true)
            .open(path)
            .context("Opening VMulti")?;
        Ok(Some(Self {
            parent: selected.unwrap(),
            file,
            absolute,
            has_keyboard,
        }))
    }

    fn report(&mut self, input: &[u8]) -> Result<()> {
        let mut packet = [0; CONTROL_LEN];
        packet[0] = 0x40;
        packet[1] = input.len() as u8;
        packet[2..2 + input.len()].copy_from_slice(input);
        let n = self.file.write(&packet).context("VMulti HID report")?;
        ensure!(
            n == input.len() || n == CONTROL_LEN,
            "Short VMulti report ({n})"
        );
        Ok(())
    }

    pub fn mouse(&mut self, buttons: u8, x: u16, y: u16, wheel: i8) -> Result<()> {
        let [xl, xh] = (x >> 1).to_le_bytes();
        let [yl, yh] = (y >> 1).to_le_bytes();
        if self.absolute == 9 {
            self.report(&[9, buttons, xl, xh, yl, yh, wheel as u8, 0])
        } else {
            self.report(&[3, buttons, xl, xh, yl, yh, wheel as u8])
        }
    }

    pub fn at_cursor(&mut self, buttons: u8, wheel: i8) -> Result<()> {
        let p = crate::desktop::cursor()?;
        let (x, y) = crate::desktop::virtual_screen().absolute(p.x, p.y)?;
        self.mouse(buttons, x as _, y as _, wheel)
    }

    pub fn keyboard(&mut self, held: &[u16]) -> Result<()> {
        let mut input = [0; 9];
        input[0] = 7;
        let mut next = 3;
        for &vk in held {
            let code = usage(vk)?;
            if code >= 0xe0 {
                input[1] |= 1 << (code - 0xe0);
            } else if !input[3..next].contains(&code) {
                ensure!(
                    next < input.len(),
                    "VMulti supports six simultaneous non-modifier keys"
                );
                input[next] = code;
                next += 1;
            }
        }
        self.report(&input)
    }
}

fn usage(vk: u16) -> Result<u8> {
    Ok(match vk {
        VK_CONTROL | VK_LCONTROL => 0xe0,
        VK_SHIFT | VK_LSHIFT => 0xe1,
        VK_MENU | VK_LMENU => 0xe2,
        VK_LWIN => 0xe3,
        VK_RCONTROL => 0xe4,
        VK_RSHIFT => 0xe5,
        VK_RMENU => 0xe6,
        VK_RWIN => 0xe7,
        VK_A..=VK_Z => 4 + (vk - VK_A) as u8,
        VK_1..=VK_9 => 30 + (vk - VK_1) as u8,
        VK_0 => 39,
        VK_RETURN => 40,
        VK_ESCAPE => 41,
        VK_BACK => 42,
        VK_TAB => 43,
        VK_SPACE => 44,
        VK_OEM_MINUS => 45,
        VK_OEM_PLUS => 46,
        VK_OEM_4 => 47,
        VK_OEM_6 => 48,
        VK_OEM_5 => 49,
        VK_OEM_1 => 51,
        VK_OEM_7 => 52,
        VK_OEM_3 => 53,
        VK_OEM_COMMA => 54,
        VK_OEM_PERIOD => 55,
        VK_OEM_2 => 56,
        VK_CAPITAL => 57,
        VK_F1..=VK_F12 => 58 + (vk - VK_F1) as u8,
        VK_SNAPSHOT => 70,
        VK_SCROLL => 71,
        VK_PAUSE => 72,
        VK_INSERT => 73,
        VK_HOME => 74,
        VK_PRIOR => 75,
        VK_DELETE => 76,
        VK_END => 77,
        VK_NEXT => 78,
        VK_RIGHT => 79,
        VK_LEFT => 80,
        VK_DOWN => 81,
        VK_UP => 82,
        VK_NUMLOCK => 83,
        VK_DIVIDE => 84,
        VK_MULTIPLY => 85,
        VK_SUBTRACT => 86,
        VK_ADD => 87,
        VK_NUMPAD1..=VK_NUMPAD9 => 89 + (vk - VK_NUMPAD1) as u8,
        VK_NUMPAD0 => 98,
        VK_DECIMAL => 99,
        VK_OEM_102 => 100,
        VK_APPS => 101,
        _ => bail!("VMulti does not support virtual key {vk:#x}"),
    })
}

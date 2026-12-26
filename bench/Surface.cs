using System;
using System.Windows.Forms;
using System.Drawing;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.WinForms;
class Surface:Form{
 [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] static extern bool AttachThreadInput(uint f,uint t,bool b);
 [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
 void ActivateSurface(){
    uint thread=GetCurrentThreadId(), current=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
    bool attach=current!=thread && AttachThreadInput(thread,current,true);
    try{SetForegroundWindow(Handle);Activate();Focus();}finally{if(attach)AttachThreadInput(thread,current,false);}
 }
 Surface(string url,int width){
    Text="Trial";StartPosition=FormStartPosition.Manual;FormBorderStyle=FormBorderStyle.None;AutoScaleMode=AutoScaleMode.None;Bounds=new Rectangle(0,160,width,width*9/16);TopMost=true; BackColor=Color.White;
    if(url=="names"){
       var random=new Random();
       Func<int,string> nameOf=n=>{
          var name="";
          for(int j=0;j<n;j++)name+="bdgkmnprstvz"[random.Next(12)].ToString()+"aeou"[random.Next(4)];
          return char.ToUpper(name[0])+name.Substring(1);
       };
       var title=new Label{Text="Name register",Bounds=new Rectangle(0,90,Width,90),TextAlign=ContentAlignment.MiddleCenter,Font=new Font("Segoe UI",26,FontStyle.Bold)};
       var status=new Label{Bounds=new Rectangle(0,Height-130,Width,74),TextAlign=ContentAlignment.MiddleCenter,Font=new Font("Segoe UI",19)};
       Func<string,int,Button> row=(text,top)=>{
          var button=new Button{Text=text,FlatStyle=FlatStyle.System,Font=new Font("Segoe UI",21),Bounds=new Rectangle(Width/4,top,Width/2,82),TabStop=false};
          Controls.Add(button);
          return button;
       };
       Controls.Add(title); Controls.Add(status);
       var open=row("Show names",Height/2-41);
       open.Click+=delegate{
          open.Hide();title.Text="Choose a name";
          var names=new[]{nameOf(2),nameOf(5)};
          if(random.Next(2)==1)Array.Reverse(names);
          for(int k=0;k<2;k++){
             var option=row(names[k],Height/2-92+108*k);
             option.Click+=delegate{
                title.Text="Selected "+option.Text;
                status.Text="Confirmation code   "+random.Next(1000,10000);
             };
          }
       };
       Shown+=delegate{ActivateSurface();Text="Ready";};
       return;
    }
    Height=Math.Min(840,Screen.PrimaryScreen.WorkingArea.Bottom-Top);
    if(url=="draft"){
       var draft=new RichTextBox{Dock=DockStyle.Fill,Font=new Font("Segoe UI",23),BorderStyle=BorderStyle.None,DetectUrls=false,Text="Workshop agenda\n\nMonday  10 am\n\nVenue   North Hall\n\nBudget   4500\n\nGuest speaker   Rina Das\n\nBring a sketchbook"};
       Padding=new Padding(210,165,140,80);Controls.Add(draft);
       Shown+=delegate{ActivateSurface();draft.Focus();Text="Ready";};
       return;
    }
    var editor=new WebView2{Dock=DockStyle.Fill,CreationProperties=new CoreWebView2CreationProperties{UserDataFolder=System.IO.Path.Combine(Application.StartupPath,"profiles",Guid.NewGuid().ToString("N"))}};
    Controls.Add(editor);
    Shown+=async delegate{
       ActivateSurface();
       try{
         await editor.EnsureCoreWebView2Async();
         var w=editor.CoreWebView2;
         w.IsMuted=true;w.Settings.AreDevToolsEnabled=false;w.Settings.AreDefaultContextMenusEnabled=false;
         w.NewWindowRequested+=(s,e)=>{e.Handled=true;};
         w.PermissionRequested+=(s,e)=>{e.State=Microsoft.Web.WebView2.Core.CoreWebView2PermissionState.Deny;};
         w.DownloadStarting+=(s,e)=>{e.Cancel=true;};
         w.NavigationStarting+=(s,e)=>{var dest=new Uri(e.Uri);if(dest.Host!=new Uri(url).Host || dest.Scheme!=new Uri(url).Scheme)e.Cancel=true;};
         w.NavigationCompleted+=(s,e)=>{if(Text=="Trial"){ActivateSurface();editor.Focus();Text=e.IsSuccess?"Ready":"Failed";}};
         editor.Source=new Uri(url);
       } catch{Close();}
    };
 }
 [STAThread] static void Main(string[] args){SetProcessDpiAwarenessContext(new IntPtr(-4));Application.EnableVisualStyles();Application.Run(new Surface(args[0],args.Length>1?int.Parse(args[1]):1200));}
}

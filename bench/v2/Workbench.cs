using System;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.WinForms;
class Workbench : Form {
    readonly bool background;
    readonly IntPtr original;
    const int WS_EX_NOACTIVATE=0x08000000;
    const uint SWP_NOACTIVATE=0x0010;
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
    protected override bool ShowWithoutActivation {get{return background;}}
    protected override CreateParams CreateParams {
        get {
            var style=base.CreateParams;
            if(background)style.ExStyle|=WS_EX_NOACTIVATE;
            return style;
        }
    }
    protected override void OnLoad(EventArgs e){
        base.OnLoad(e);
        if(background&&!SetWindowPos(Handle,new IntPtr(1),0,0,0,0,SWP_NOACTIVATE|3))throw new InvalidOperationException("Cannot place background target");
    }
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point p);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint source,uint dest,bool join);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,IntPtr pid);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    bool TryActivateMarker(IntPtr desired){
        var owner=GetForegroundWindow();
        if(owner==desired)return true;
        var current=GetCurrentThreadId();
        var prior=GetWindowThreadProcessId(owner,IntPtr.Zero);
        bool attached=current!=prior && prior!=0 && AttachThreadInput(current,prior,true);
        try{
            if(GetForegroundWindow()!=owner)return false;
            SetForegroundWindow(desired);
            marker.Activate();
        }finally{if(attached)AttachThreadInput(current,prior,false);}
        return GetForegroundWindow()==desired;
    }
    readonly string path;
    readonly Form marker = new Form();
    volatile bool done;
    void Poll(IntPtr focus) {
        using(var csv = new StreamWriter(Path.Combine(path,"cursor.csv"))) {
            csv.WriteLine("ms,x,y,foreground");
            var watch=System.Diagnostics.Stopwatch.StartNew();
            Point p;
            do {
                if(!GetCursorPos(out p)) { File.WriteAllText(Path.Combine(path,"failure"),"GetCursorPos failed");break; }
                var active=GetForegroundWindow()==focus;
                csv.WriteLine("{0},{1},{2},{3}",watch.ElapsedMilliseconds,p.X,p.Y,active?1:0);
                if(!active){File.WriteAllText(Path.Combine(path,"failure"),"Observer lost foreground");break;}
                Thread.Sleep(2);
            } while(!done);
        }
    }
    Workbench(string url,string folder,int port,bool background) {
        this.background=background;
        original=GetForegroundWindow();
        path=folder;
        Text="Target";StartPosition=FormStartPosition.Manual;FormBorderStyle=FormBorderStyle.None; AutoScaleMode=AutoScaleMode.None;
        Bounds=new Rectangle(0,160,960,840);TopMost=!background;ShowInTaskbar=!background;
        marker.Text="Observer";marker.FormBorderStyle=FormBorderStyle.None;
        marker.StartPosition=FormStartPosition.Manual;marker.AutoScaleMode=AutoScaleMode.None;
        marker.Bounds=new Rectangle(10,70,340,55);marker.TopMost=true;
        marker.Controls.Add(new Label{Dock=DockStyle.Fill, TextAlign=ContentAlignment.MiddleCenter,Text="Background input trial",ForeColor=Color.White,BackColor=Color.DarkSlateBlue, Font=new Font("Segoe UI",13)});
        var view=new WebView2 { Dock=DockStyle.Fill, CreationProperties=new CoreWebView2CreationProperties { UserDataFolder=Path.Combine(folder,"profile"), AdditionalBrowserArguments="--remote-debugging-address=127.0.0.1 --remote-debugging-port="+port }};
        Controls.Add(view);
        var loop=new System.Windows.Forms.Timer{Interval=60};
        loop.Tick+=delegate{if(File.Exists(Path.Combine(path,"stop"))){done=true;Close();}};
        loop.Start();
        var expected=new Uri(url);
        Shown+=async delegate {
            try {
                await view.EnsureCoreWebView2Async();
                var web=view.CoreWebView2;
                web.IsMuted=true;web.Settings.AreDefaultContextMenusEnabled=false;
                web.NewWindowRequested+=(s,e)=>e.Handled=true;
                web.PermissionRequested+=(s,e)=>e.State=Microsoft.Web.WebView2.Core.CoreWebView2PermissionState.Deny;
                web.DownloadStarting+=(s,e)=>e.Cancel=true;
                web.NavigationStarting+=(s,e)=>{var next=new Uri(e.Uri);e.Cancel=next.Authority!=expected.Authority || next.Scheme!=expected.Scheme;};
                bool launched=false;
                web.NavigationCompleted+=(s,e)=>{
                    if(launched)return;
                    launched=true;
                    if(!e.IsSuccess || Bounds != new Rectangle(0,160,960,840) || Screen.PrimaryScreen.Bounds.Width<1920 || Screen.PrimaryScreen.Bounds.Height<1000) {
                        File.WriteAllText(Path.Combine(path,"failure"),"Navigation or layout failed "+e.WebErrorStatus);
                        Close();return;
                    }
                    var focus=original;
                    if(!background){
                        marker.Show();
                        focus=marker.Handle;
                        if(!TryActivateMarker(focus)){
                            File.WriteAllText(Path.Combine(path,"failure"),"Observer not in foreground");Close();return;
                        }
                    }else if(focus==IntPtr.Zero||GetForegroundWindow()!=focus||focus==Handle){
                        File.WriteAllText(Path.Combine(path,"failure"),"Original foreground changed");Close();return;
                    }
                    new Thread(()=>Poll(focus)).Start();
                    File.WriteAllText(Path.Combine(path,"hwnd"),Handle.ToInt64().ToString());
                };
                view.Source=expected;
            } catch(Exception ex) {File.WriteAllText(Path.Combine(path,"failure"),ex.ToString());Close();}
        };
        FormClosing+=delegate{done=true;marker.Close();};
    }
    [STAThread] static void Main(string[] args) {
        SetProcessDpiAwarenessContext((IntPtr)(-4));Application.EnableVisualStyles();
        Application.Run(new Workbench(args[0],args[1],int.Parse(args[2]),args[3]=="todo"));
    }
}

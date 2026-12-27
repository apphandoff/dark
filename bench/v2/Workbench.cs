using System;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using Microsoft.Web.WebView2.WinForms;
class Workbench : Form {
    readonly IntPtr original;
    const int WS_EX_NOACTIVATE=0x08000000;
    static readonly IntPtr HWND_TOPMOST=new IntPtr(-1);
    const uint SWP_NOACTIVATE=0x0010;
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
    protected override bool ShowWithoutActivation {get{return true;}}
    protected override CreateParams CreateParams {
        get {
            var style=base.CreateParams;
            style.ExStyle|=WS_EX_NOACTIVATE;
            return style;
        }
    }
    protected override void OnLoad(EventArgs e){
        base.OnLoad(e);
        if(!SetWindowPos(Handle,HWND_TOPMOST,0,0,0,0,SWP_NOACTIVATE|3))throw new InvalidOperationException("Cannot place background target");
    }
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point p);
    readonly string path;
    volatile bool done;
    void Poll(IntPtr focus, IntPtr target) {
        using(var csv = new StreamWriter(Path.Combine(path,"cursor.csv"))) {
            csv.WriteLine("ms,x,y,foreground");
            var watch=System.Diagnostics.Stopwatch.StartNew();
            Point p;
            do {
                if(!GetCursorPos(out p)) { File.WriteAllText(Path.Combine(path,"failure"),"GetCursorPos failed");break; }
                var current=GetForegroundWindow();
                var active=current==focus;
                csv.WriteLine("{0},{1},{2},{3}",watch.ElapsedMilliseconds,p.X,p.Y,active?1:0);
                if(current==target){File.WriteAllText(Path.Combine(path,"failure"),"Background target gained foreground");break;}
                Thread.Sleep(2);
            } while(!done);
        }
    }
    Workbench(string url,string folder,int port) {
        original=GetForegroundWindow();
        path=folder;
        Text="Target";StartPosition=FormStartPosition.Manual;FormBorderStyle=FormBorderStyle.None; AutoScaleMode=AutoScaleMode.None;
        Bounds=new Rectangle(0,160,960,840);ShowInTaskbar=false;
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
                    if(focus==IntPtr.Zero||focus==Handle){File.WriteAllText(Path.Combine(path,"failure"),"No original foreground");Close();return;}
                    var target=Handle;
                    new Thread(()=>Poll(focus,target)).Start();
                    File.WriteAllText(Path.Combine(path,"hwnd"),Handle.ToInt64().ToString());
                };
                view.Source=expected;
            } catch(Exception ex) {File.WriteAllText(Path.Combine(path,"failure"),ex.ToString());Close();}
        };
        FormClosing+=delegate{done=true;};
    }
    [STAThread] static void Main(string[] args) {
        SetProcessDpiAwarenessContext((IntPtr)(-4));Application.EnableVisualStyles();
        Application.Run(new Workbench(args[0],args[1],int.Parse(args[2])));
    }
}

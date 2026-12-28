using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;
using System.IO;
using System.Collections.Generic;
using System.Windows.Automation;
using System.Web.Script.Serialization;

class Observe {
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr h, out int p);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, int flags);
    [StructLayout(LayoutKind.Sequential)] struct Rect {public int x,y,right,bottom;}
    static IntPtr target;
    static int pid, limit;

    static Rect Check() {
        int p;
        Rect r;
        if(GetWindowThreadProcessId(target,out p)==0 || p!=pid || !GetWindowRect(target,out r) ||
           r.x<0 || r.right>limit || r.right-r.x<100 || r.bottom-r.y<100)
            throw new Exception("Target escaped");
        return r;
    }
    static void Save(string name) {
        Rect r=Check();
        using(var image=new Bitmap(r.right-r.x,r.bottom-r.y,PixelFormat.Format24bppRgb)){
            using(var g=Graphics.FromImage(image)){
                var dc=g.GetHdc();
                try{if(!PrintWindow(target,dc,2))throw new Exception("PrintWindow failed");}
                finally{g.ReleaseHdc(dc);}
            }
            Check();
            image.Save(name,ImageFormat.Png);
        }
    }
    static void Read() {
        Check();
        var all=new List<object>();
        var root=AutomationElement.FromHandle(target);
        var nodes=root.FindAll(TreeScope.Subtree,Condition.TrueCondition);
        foreach(AutomationElement el in nodes){
            try{
                var c=el.Current;
                if(c.IsPassword)continue;
                object p;
                string value=null, text=null;
                if(el.TryGetCurrentPattern(ValuePattern.Pattern,out p))
                    value=((ValuePattern)p).Current.Value;
                if((c.ControlType==ControlType.Edit || c.ControlType==ControlType.Document) && el.TryGetCurrentPattern(TextPattern.Pattern,out p))
                    text=((TextPattern)p).DocumentRange.GetText(16000);
                all.Add(new {role=c.ControlType.ProgrammaticName,name=c.Name,value,text,focus=c.HasKeyboardFocus,offscreen=c.IsOffscreen});
            } catch(ElementNotAvailableException){} catch(InvalidOperationException){}
        }
        Check();
        File.WriteAllText("uia.json",new JavaScriptSerializer(){MaxJsonLength=16000000}.Serialize(all));
    }
    static int Main(string[] args){
        try{
            SetProcessDpiAwarenessContext(new IntPtr(-4));
            target=new IntPtr(long.Parse(args[0]));
            pid=int.Parse(args[1]);
            limit=int.Parse(args[2]);
            if(args[3]=="read")Read();
            else if(args[3]=="capture"){
                Directory.CreateDirectory("frames");
                int frames=0;
                while(!File.Exists("stop") && frames<1800) {
                    long ms=DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
                    Save(Path.Combine("frames",ms+".png"));
                    if(++frames==1)File.WriteAllText("ready","");
                    Thread.Sleep(300);
                }
                Save("after.png");
            } else return 2;
            return 0;
        } catch(Exception e) { Console.Error.WriteLine(e.Message); return 1; }
    }
}

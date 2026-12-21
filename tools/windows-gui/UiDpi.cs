using System;
using System.Drawing;
using System.Windows.Forms;

[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

namespace Wbd.Presentation {
    internal static class UiDpi {
        internal static void Begin(Form form, Type owner, Size client) {
            form.AutoScaleDimensions=new SizeF(96F,96F);
            form.AutoScaleMode=AutoScaleMode.Dpi;
            form.ClientSize=client;
            form.Icon=Icon.ExtractAssociatedIcon(owner.Assembly.Location) ?? SystemIcons.Application;
        }

        static int ScalePixels(Control control,int value) {
            return (value*control.DeviceDpi+48)/96;
        }

        internal static void FitScreen(Form form, Size minimum) {
            Action fit=()=>{
                if(form.IsDisposed||form.WindowState!=FormWindowState.Normal)return;
                Rectangle area=Screen.FromRectangle(form.Bounds).WorkingArea;
                int width=Math.Min(form.Width,area.Width);
                int height=Math.Min(form.Height,area.Height);
                form.MinimumSize=new Size(Math.Min(ScalePixels(form,minimum.Width),area.Width),
                                          Math.Min(ScalePixels(form,minimum.Height),area.Height));
                if(width!=form.Width||height!=form.Height)
                    form.Bounds=new Rectangle(Math.Max(area.Left,Math.Min(form.Left,area.Right-width)),
                         Math.Max(area.Top,Math.Min(form.Top,area.Bottom-height)),width,height);
            };
            form.Shown+=(sender,e)=>fit();
            form.DpiChanged+=(sender,e)=>{if(form.IsHandleCreated)form.BeginInvoke(fit);};
        }
    }
}

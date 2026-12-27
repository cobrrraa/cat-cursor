using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows.Forms;
using System.Windows.Threading;

static class Program
{
    const string Id=@"Local\CatCursor.Home.v14";
    static Tray tray;
    [STAThread] static int Main(string[] args){
        try {return Run(LoginStart.Background(args));} catch(Exception e){Oops(e);return 2;}
    }
    static int Run(bool background)
    {
        using (var one = new Mutex(true, Id, out bool first)) using (var show = new EventWaitHandle(false, EventResetMode.AutoReset, Id + ".Show"))
        {
            if (!first) { if (!background) show.Set(); return 0; }       // already running: just open its window
            Application.EnableVisualStyles(); Application.SetCompatibleTextRenderingDefault(false);
            var app = new System.Windows.Application { ShutdownMode = System.Windows.ShutdownMode.OnExplicitShutdown };
            var model = new Model();
            if (!File.Exists(Path.Combine(Store.Folder, "settings.json")))
            {
                if (background || new FirstRun(model).ShowDialog() != true) return 0;
            }
            else if (!background && LoginStart.OtherCopy() is string previous)
            {
                if (new FirstRun(model, previous).ShowDialog() != true) return 0;
            }
            var overlay = new Overlay(model); tray = new Tray(model, overlay, app);
            model.Toggled += () => { if (model.set.enabled) overlay.Start(); else overlay.Stop(); };
            if (model.set.enabled) overlay.Start();
            if (!background) tray.OpenStudio();
            app.SessionEnding += (o, e) => { overlay.Stop(); model.Save(); };
            var wait = ThreadPool.RegisterWaitForSingleObject(show, (o, t) => app.Dispatcher.BeginInvoke(new Action(tray.OpenStudio)), null, -1, false);
            app.Run();
            wait.Unregister(null); overlay.Stop(); model.Save(); tray.Dispose(); return 0;
        }
    }
    static int told;
    public static void Oops(Exception e){
        if(Interlocked.Exchange(ref told,1)==0)
            MessageBox.Show(e.Message,"Cat Cursor • Дом",MessageBoxButtons.OK,MessageBoxIcon.Warning);
    }
}
sealed class Tray : NativeWindow, IDisposable
{
    readonly Model model; readonly Overlay overlay; readonly System.Windows.Application app; readonly NotifyIcon icon; Studio studio; string drawn; IntPtr handle;

    public Tray(Model m, Overlay o, System.Windows.Application a)
    {
        model = m; overlay = o; app = a; CreateHandle(new CreateParams());
        icon = new NotifyIcon { Text = "Cat Cursor • Дом", ContextMenuStrip = new ContextMenuStrip { ImageScalingSize = new Size(28, 28) } };
        icon.MouseClick += (s, e) => { if (e.Button == MouseButtons.Left) OpenStudio(); };
        icon.ContextMenuStrip.Opening += (s, e) => { Fill(icon.ContextMenuStrip.Items); e.Cancel = false; };
        // Opening populates the menu, including the gallery thumbnails, on demand.
        Draw(); icon.Visible = true; model.Changed += Draw;
    }

    /// The icon follows the chosen style.
    void Draw()
    {
        var s = model.Current; if (drawn == s.Key) return; drawn = s.Key;
        using (var b = Still.Head(s, Math.Max(16, SystemInformation.SmallIconSize.Width))) { var h = b.GetHicon(); icon.Icon = Icon.FromHandle(h); if (handle != IntPtr.Zero) Native.DestroyIcon(handle); handle = h; }
    }
    static void ClearItems(ToolStripItemCollection items)
    {
        while (items.Count > 0)
        {
            var item = items[0];
            items.RemoveAt(0);
            if (item is ToolStripDropDownItem group && group.HasDropDownItems)
                ClearItems(group.DropDownItems);
            var image = item.Image;
            item.Image = null;
            image?.Dispose();
            item.Dispose();
        }
    }
    void Fill(ToolStripItemCollection l)
    {
        void Add(string t, Action a, bool on = false, string keys = null, bool ok = true) => l.Add(new ToolStripMenuItem(t, null, (s, e) => a()) { Checked = on, ShortcutKeyDisplayString = keys, Enabled = ok });
        ClearItems(l);
        Add(Lang.L(model.set.enabled ? "menu.off" : "menu.on"), () => model.Toggle(!model.set.enabled)); l.Add(new ToolStripSeparator());
        var styles = new ToolStripMenuItem(Lang.L("menu.style")); ((ToolStripDropDownMenu)styles.DropDown).ImageScalingSize = new Size(28, 28);
        foreach (var s in model.All) { string id = s.id; styles.DropDownItems.Add(new ToolStripMenuItem(s.Title.Replace("&", "&&"), Studio.ThumbPicture(s, 56), (o, e) => model.Select(id)) { Checked = id == model.Current.id }); }
        l.Add(styles);
        Add(Lang.L(overlay.HasYarn ? "menu.yarnAway" : "menu.yarnThrow"), overlay.ToggleYarn, ok: model.set.enabled);
        l.Add(new ToolStripSeparator());
        Add(Lang.L("menu.customize"), OpenStudio); Add("Выйти перед игрой", () => { overlay.Stop(); app.Shutdown(); });
    }
    public void OpenStudio()
    {
        if (studio == null) { studio = new Studio(model); studio.Closed += (o, e) => studio = null; System.Windows.Forms.Integration.ElementHost.EnableModelessKeyboardInterop(studio); }
        if (studio.WindowState == System.Windows.WindowState.Minimized) studio.WindowState = System.Windows.WindowState.Normal;
        studio.Show(); studio.Activate();
    }
    public void Dispose()
    {
        model.Changed -= Draw;
        icon.Visible = false;
        var menu = icon.ContextMenuStrip;
        icon.Dispose();
        ClearItems(menu.Items);
        menu.Dispose();
        if (handle != IntPtr.Zero) Native.DestroyIcon(handle);
        DestroyHandle();
    }
}

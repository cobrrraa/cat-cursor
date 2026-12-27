using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Pipes;
using System.Linq;
using System.Text;
using System.Threading;
using System.Windows;
using System.Windows.Threading;
using System.Web.Script.Serialization;

static class PipeClient
{
    static readonly JavaScriptSerializer Js = new JavaScriptSerializer { MaxJsonLength = 2 * 1024 * 1024 };

    public static string ExtractShortName(string pipePath)
    {
        if (string.IsNullOrEmpty(pipePath)) return "CatCursorHomeRustExp";
        const string prefix = @"\\.\pipe\";
        return pipePath.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)
            ? pipePath.Substring(prefix.Length)
            : pipePath;
    }

    public static Dictionary<string, object> Call(string pipeShortName, object request)
    {
        try
        {
            using (var client = new NamedPipeClientStream(".", pipeShortName, PipeDirection.InOut, PipeOptions.None))
            {
                client.Connect(1500);
                byte[] body = Encoding.UTF8.GetBytes(Js.Serialize(request));
                byte[] len = BitConverter.GetBytes(body.Length);
                client.Write(len, 0, 4);
                client.Write(body, 0, body.Length);
                client.Flush();

                byte[] rlen = new byte[4];
                if (!ReadExact(client, rlen)) return null;
                int n = BitConverter.ToInt32(rlen, 0);
                if (n <= 0 || n > 2 * 1024 * 1024) return null;
                byte[] rbody = new byte[n];
                if (!ReadExact(client, rbody)) return null;
                return Js.DeserializeObject(Encoding.UTF8.GetString(rbody)) as Dictionary<string, object>;
            }
        }
        catch
        {
            return null;
        }
    }

    static bool ReadExact(Stream s, byte[] buf)
    {
        int off = 0;
        while (off < buf.Length)
        {
            int r = s.Read(buf, off, buf.Length - off);
            if (r <= 0) return false;
            off += r;
        }
        return true;
    }
}

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        try
        {
            string pipePath = @"\\.\pipe\CatCursorHomeRustExp";
            bool hiddenBench = false;
            bool firstRunOnly = false;
            int closeAfterMs = 0;
            bool? overridePause = null;
            int firstTab = 0;

            for (int i = 0; i < args.Length; i++)
            {
                string a = args[i];
                if (a == "--pipe" && i + 1 < args.Length) pipePath = args[++i];
                else if (a.StartsWith("--pipe=")) pipePath = a.Substring(7);
                else if (a == "--data-dir" && i + 1 < args.Length) Store.Folder = args[++i];
                else if (a.StartsWith("--data-dir=")) Store.Folder = a.Substring(11);
                else if (a == "--core-exe" && i + 1 < args.Length) LoginStart.TargetExe = args[++i];
                else if (a.StartsWith("--core-exe=")) LoginStart.TargetExe = a.Substring(11);
                else if (a == "--autostart-name" && i + 1 < args.Length) LoginStart.RegistryName = args[++i];
                else if (a.StartsWith("--autostart-name=")) LoginStart.RegistryName = a.Substring(17);
                else if (a == "--first-run-only") firstRunOnly = true;
                else if (a == "--hidden-bench") hiddenBench = true;
                else if (a.StartsWith("--close-after-ms=")) int.TryParse(a.Substring(17), out closeAfterMs);
                else if (a == "--pause-preview=false") overridePause = false;
                else if (a == "--pause-preview=true") overridePause = true;
                else if (a.StartsWith("--tab=")) int.TryParse(a.Substring(6), out firstTab);
            }

            Directory.CreateDirectory(Store.Folder);
            string pipeShort = PipeClient.ExtractShortName(pipePath);

            var app = new Application { ShutdownMode = ShutdownMode.OnExplicitShutdown };
            var model = new Model();

            if (firstRunOnly)
            {
                string previous = File.Exists(Path.Combine(Store.Folder, "settings.json"))
                    ? LoginStart.OtherCopy()
                    : null;
                var fr = new FirstRun(model, previous);
                bool ok = fr.ShowDialog() == true;
                return ok ? 0 : 10;
            }

            // Single-instance activation event so clicking tray or re-launching Core brings this Editor to front
            string showEventName = @"Local\CatCursorEditor." + pipeShort + ".Show";
            using (var showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, showEventName))
            {
                // Pull authoritative state from Rust Core if connected
                var state = PipeClient.Call(pipeShort, new Dictionary<string, object> { ["cmd"] = "get_state" });
                if (state != null && state.TryGetValue("settings", out var sObj) && sObj is Dictionary<string, object> sd)
                {
                    var js = new JavaScriptSerializer();
                    var loaded = js.Deserialize<Settings>(js.Serialize(sd));
                    if (loaded != null)
                    {
                        model.set = loaded;
                        model.set.size = Math.Max(36, Math.Min(150, model.set.size));
                        model.set.opacity = Math.Max(0.3, Math.Min(1, model.set.opacity));
                        Lang.Use(model.set.language);
                        Model.Red = model.set.look != "parts";
                    }
                    if (state.TryGetValue("custom", out var cObj) && cObj is object[] arr)
                    {
                        model.custom.Clear();
                        foreach (var item in arr)
                            if (item is Dictionary<string, object> d)
                                model.custom.Add(Style.FromJson(d));
                    }
                    model.Select(model.set.selected);
                }

                if (overridePause.HasValue) model.set.pausePreview = overridePause.Value;

                // Real-time sync back to Rust Core over Named Pipe
                Action<Settings, List<Style>> sync = (s, custom) =>
                {
                    var payload = new Dictionary<string, object>
                    {
                        ["cmd"] = "set_state",
                        ["settings"] = s,
                        ["custom"] = custom.ToArray().Select(x => x.ToJson()).ToArray()
                    };
                    PipeClient.Call(pipeShort, payload);
                };
                model.OnSyncToCore = sync;
                model.Changed += () => sync(model.set, model.custom);
                model.Toggled += () => sync(model.set, model.custom);
                model.Spoke += () => sync(model.set, model.custom);

                var studio = new Studio(model, firstTab);
                studio.Closed += (o, e) => app.Shutdown();
                if (hiddenBench)
                {
                    studio.ShowActivated = false;
                    studio.ShowInTaskbar = false;
                    studio.WindowStartupLocation = WindowStartupLocation.Manual;
                    studio.Left = -8000;
                    studio.Top = -8000;
                }
                if (closeAfterMs > 0)
                {
                    var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(closeAfterMs) };
                    timer.Tick += (o, e) => { timer.Stop(); studio.Close(); };
                    timer.Start();
                }

                var wait = ThreadPool.RegisterWaitForSingleObject(showEvent, (o, t) =>
                {
                    app.Dispatcher.BeginInvoke(new Action(() =>
                    {
                        if (studio.WindowState == WindowState.Minimized) studio.WindowState = WindowState.Normal;
                        studio.Show();
                        studio.Activate();
                    }));
                }, null, -1, false);

                app.MainWindow = studio;
                studio.Show();
                if (overridePause.HasValue)
                {
                    typeof(Studio).GetMethod("SyncRendering", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)?.Invoke(studio, null);
                }
                app.Run();
                wait.Unregister(null);
            }
            return 0;
        }
        catch (Exception e)
        {
            Console.Error.WriteLine(e);
            return 2;
        }
    }

    public static void Oops(Exception e)
    {
        Console.Error.WriteLine(e);
    }
}

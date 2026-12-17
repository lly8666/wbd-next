// Real WinForms profile and exact current Go/Rust --check-config only.
// No Connect, driver installer, network probe, or synthetic Applied receipt.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Wbd.Gui;

public static class M0OuterGui {
    const string IPv6 = "2001:db8:81::7";
    const string IPv4 = "198.51.100.7";
    const string Host = "outer.example.invalid";
    const string TLSName = "borrow.example.test";

    static void Need(bool ok, string detail) {
        if (!ok) throw new InvalidOperationException(detail);
    }

    static void EqualsValue(Dictionary<string, object> row, string key, string want) {
        object value;
        Need(row.TryGetValue(key, out value) && Convert.ToString(value) == want,
            key + " expected " + want + ", got " + Convert.ToString(value));
    }

    static IEnumerable<Label> Labels(Control root) {
        if (root is Label) yield return (Label)root;
        foreach (Control control in root.Controls)
            foreach (Label label in Labels(control)) yield return label;
    }

    static IEnumerable<ComboBox> Combos(Control root) {
        if (root is ComboBox) yield return (ComboBox)root;
        foreach (Control control in root.Controls)
            foreach (ComboBox box in Combos(control)) yield return box;
    }

    static ComboBox QoSCombo(Control form, params string[] values) {
        var box = Combos(form).Single(c => c.Items.Count == values.Length &&
            c.Items.OfType<Choice>().Select(x => x.Value).SequenceEqual(values));
        Need(box.DropDownStyle == ComboBoxStyle.DropDownList, "QoS choices must be a drop-down");
        return box;
    }

    static string Selection(ComboBox box) {
        var choice = box.SelectedItem as Choice;
        return choice == null ? null : choice.Value;
    }

    static void WaitUI(Task task) {
        var clock = Stopwatch.StartNew();
        while (!task.IsCompleted && clock.ElapsedMilliseconds < 24000) {
            Application.DoEvents();
            Thread.Sleep(20);
        }
        Need(task.IsCompleted, "WinForms validation did not finish");
        task.GetAwaiter().GetResult();
    }

    static string WriteConfig(PortableStore store, Profile profile) {
        var values = store.Effective(profile);
        Need(!values.ContainsKey("derived-inner-tun-mtu") && !values.ContainsKey("inner-mtu"),
            "derived MTU became a saved input");
        // This remains a fixture-local file with dummy credentials.
        const string path = "data/outer-gui-config.json";
        store.WriteAtomic(path, store.Json.Serialize(values));
        return store.InRoot(path);
    }

    static Dictionary<string, object> Check(ClientSession cli, string path, string address,
            string family, string outer, string record, string inner,
            string priority = "normal", string scheduler = "flow-fair") {
        // A real child process with the bundled current-source engine DLL.
        // Run without capturing the WinForms synchronization context.
        var actual = Task.Run(() => cli.ValidateAsync(path)).GetAwaiter().GetResult();
        EqualsValue(actual, "native-v4-product", "true");
        EqualsValue(actual, "server-ip", address);
        EqualsValue(actual, "server-name", TLSName);
        EqualsValue(actual, "server-port", "8443");
        EqualsValue(actual, "outer-family", family);
        EqualsValue(actual, "mtu", outer);
        EqualsValue(actual, "client-record-limit", record);
        EqualsValue(actual, "derived-inner-tun-mtu", inner);
        EqualsValue(actual, "client-priority", priority);
        EqualsValue(actual, "packet-scheduler", scheduler);
        Console.WriteLine("M0_OUTER_GUI_CASE family=" + family + " outer=" + outer +
            " record=" + record + " auto_inner=" + inner +
            " client_priority=" + priority + " packet_scheduler=" + scheduler);
        return new Dictionary<string, object> {
            {"address", address}, {"outer_family", family}, {"outer_mtu", int.Parse(outer)},
            {"record_cap", int.Parse(record)}, {"auto_inner_ipv4_mtu", int.Parse(inner)},
            {"client_priority", priority}, {"packet_scheduler", scheduler}
        };
    }

    [STAThread] public static int Main(string[] args) {
        try {
            Need(args.Length == 1, "expected fresh fixture directory");
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            var store = new PortableStore(Path.GetFullPath(args[0]));
            var profile = store.Book.Profiles.Single();
            EqualsValue(profile.Values, "client-priority", "normal");
            EqualsValue(profile.Values, "packet-scheduler", "flow-fair");
            // Open a legacy portable profile whose two new QoS keys are absent.
            profile.Values.Remove("client-priority");
            profile.Values.Remove("packet-scheduler");
            store.Save();
            store = new PortableStore(store.Root);
            profile = store.Book.Profiles.Single();
            Need(!profile.Values.ContainsKey("client-priority") && !profile.Values.ContainsKey("packet-scheduler"),
                "legacy portable file did not remain readable without QoS keys");
            var serverField = store.Fields.Single(f => f.Key == "server-ip");
            var mtuField = store.Fields.Single(f => f.Key == "mtu");
            Need(serverField.Label.Contains("IPv4") && serverField.Label.Contains("IPv6") &&
                serverField.Hint.Contains("IPv6 无需方括号"), "dual-family endpoint label/hint missing");
            Need(!mtuField.Managed && Convert.ToInt32(mtuField.Default) == 1460 &&
                mtuField.Hint.Contains("1280") &&
                !store.Fields.Any(f => f.Key == "derived-inner-tun-mtu" || f.Key == "inner-mtu"),
                "one editable outer MTU with default 1460 and IPv6 floor 1280");
            var cases = new Dictionary<string, object>();
            var cli = new ClientSession(store);
            // Deliberately do not detect/install drivers. MainForm owns cli.
            using (var form = new MainForm(store, cli, () => new DependencyState())) {
                form.Show();
                Application.DoEvents();
                var labels = Labels(form).Select(l => l.Text).ToList();
                Need(labels.Contains(serverField.Label) &&
                    labels.Any(s => s.Contains("外层支持 IPv4 和 IPv6；隧道只传输 IPv4 业务。")),
                    "real WinForms endpoint label or IPv4-only inner notice missing");
                Need(labels.Contains("客户端优先级") && labels.Contains("流量调度"), "QoS labels missing");
                var priority = QoSCombo(form, "low", "normal", "high");
                var scheduler = QoSCombo(form, "flow-fair", "small-strict");
                Need(Selection(priority) == "normal" && Selection(scheduler) == "flow-fair",
                    "legacy profile did not select the visible default QoS values");
                Label mtu = Labels(form).Single(l => l.Text.Contains("自动内层 MTU") &&
                    l.Text.Contains("OS 应用：未验证"));
                form.SetEditor("server-ip", IPv6);
                form.SetEditor("server-name", TLSName);
                form.SetEditor("server-port", "8443");
                form.SetEditor("account", "outer-test");
                form.SetEditor("username", "outer-test");
                form.SetEditor("password", "not-real-password");
                form.SetEditor("route-key-hex", new string('a', 64));
                form.SetEditor("tunnel-id", "00112233445566778899aabbccddeeff");
                form.SetEditor("installation-id", "11112222333344445555666677778888");
                form.SetEditor("lease4", "10.66.0.7/32");

                // Test the default, not an MTU typed into the editor.
                WaitUI(form.ValidateSelectedAsync());
                Need(form.StateText.Contains("尚未建立网络连接"), "validation implied a connection");
                var reopened = new PortableStore(store.Root);
                var saved = reopened.Book.Profiles.Single(p => p.Id == profile.Id);
                EqualsValue(saved.Values, "server-ip", IPv6);
                EqualsValue(saved.Values, "server-name", TLSName);
                EqualsValue(saved.Values, "mtu", "1460");
                cases["ipv6_default"] = Check(cli, WriteConfig(reopened, saved), IPv6,
                    "IPv6", "1460", "1400", "1369");

                var legacy = reopened.Effective(saved);
                legacy.Remove("client-priority");
                legacy.Remove("packet-scheduler");
                reopened.WriteAtomic("data/outer-gui-legacy.json", reopened.Json.Serialize(legacy));
                cases["ipv6_legacy_qos"] = Check(cli, reopened.InRoot("data/outer-gui-legacy.json"), IPv6,
                    "IPv6", "1460", "1400", "1369");

                form.SetEditor("mtu", "1280");
                form.SetEditor("client-priority", "high");
                form.SetEditor("packet-scheduler", "small-strict");
                form.SaveEditor();
                reopened = new PortableStore(store.Root);
                saved = reopened.Book.Profiles.Single(p => p.Id == profile.Id);
                EqualsValue(saved.Values, "client-priority", "high");
                EqualsValue(saved.Values, "packet-scheduler", "small-strict");
                form.SetEditor("client-priority", "normal");
                form.SetEditor("packet-scheduler", "flow-fair");
                form.LoadEditor();
                Need(Selection(priority) == "high" && Selection(scheduler) == "small-strict", "saved QoS not loaded in editors");
                cases["ipv6_min"] = Check(cli, WriteConfig(reopened, saved), IPv6,
                    "IPv6", "1280", "1220", "1189", "high", "small-strict");

                foreach (var invalid in new[] { "client-priority", "packet-scheduler" }) {
                    var badQoS = reopened.Effective(saved);
                    badQoS[invalid] = "not-a-choice";
                    reopened.WriteAtomic("data/outer-gui-bad-qos.json", reopened.Json.Serialize(badQoS));
                    bool badRejected = false;
                    try { Task.Run(() => cli.ValidateAsync(reopened.InRoot("data/outer-gui-bad-qos.json"))).GetAwaiter().GetResult(); }
                    catch (InvalidDataException err) { badRejected = err.Message.Contains(invalid + " must be"); }
                    Need(badRejected, "invalid QoS configuration was accepted: " + invalid);
                }

                form.SetEditor("mtu", "1279");
                bool rejected = false;
                try { WaitUI(form.ValidateSelectedAsync()); }
                catch (InvalidDataException err) {
                    rejected = err.Message.Contains("native V4 Rust startup MTU/cap/DLL invalid");
                }
                Need(rejected, "IPv6 MTU below the native minimum was not rejected");

                form.SetEditor("mtu", "1460");
                form.SetEditor("server-ip", IPv4);
                form.SetEditor("client-priority", "low");
                form.SetEditor("packet-scheduler", "flow-fair");
                form.SaveEditor();
                cases["ipv4_default"] = Check(cli, WriteConfig(store, profile), IPv4,
                    "IPv4", "1460", "1420", "1389", "low", "flow-fair");

                form.SetEditor("server-ip", Host);
                form.SetEditor("client-priority", "normal");
                form.SaveEditor();
                cases["host_pending"] = Check(cli, WriteConfig(store, profile), Host,
                    "A-preferred/AAAA-pending", "1460", "1420", "1389");
                Need(!cli.Active && !ClientSession.HasNetworkResidue(store) &&
                    mtu.Text.Contains("OS 应用：未验证"), "config validation changed live/OS state");
            }
            store.WriteAtomic("gui-cases.json", store.Json.Serialize(new Dictionary<string, object> {
                {"cases", cases}, {"ipv6_below_1280_rejected", true}, {"ipv6_profile_reopened", true},
                {"qos_gui_reload", true}, {"qos_legacy_defaults", true}, {"qos_invalid_config_rejected", true}
            }));
            return 0;
        } catch (Exception err) {
            Console.Error.WriteLine("M0_OUTER_GUI_FAIL " + err);
            return 1;
        }
    }
}

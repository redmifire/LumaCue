using System;
using System.IO;
using System.Diagnostics;
using System.Threading;
using System.Security.Cryptography;
using System.Windows.Forms;

class Upgrade {
    static string Hash(string path) {
        using (var stream = File.OpenRead(path))
        using (var sha = SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "").ToLowerInvariant();
    }

    [STAThread]
    static int Main(string[] args) {
        if (args.Length != 4) return 2;
        var target = Path.GetFullPath(args[1]);
        var file = Path.GetFullPath(args[2]);
        var backup = target + ".bak";
        var folder = Path.GetDirectoryName(target);
        if (!target.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ||
            Path.GetDirectoryName(file) != folder || !Path.GetFileName(file).StartsWith(".lumacue-")
            || !file.EndsWith(".tmp")) return 2;
        bool swapped = false;
        try {
            Process current = null;
            try { current = Process.GetProcessById(int.Parse(args[0])); }
            catch (ArgumentException) {}
            if (current != null && !current.WaitForExit(45000)) throw new IOException("Закройте LumaCue.");
            if (Hash(file) != args[3]) throw new IOException("Ошибка проверки SHA-256.");
            for (int attempt = 0; ; attempt++) {
                try {
                    File.Replace(file, target, backup);
                    swapped = true;
                    break;
                } catch (IOException) {
                    if (attempt >= 50) throw;
                    Thread.Sleep(200);
                }
            }
            var launch = new ProcessStartInfo(target) { WorkingDirectory = folder, UseShellExecute = false };
            // PyInstaller must unpack this independent instance even for a same-name update.
            launch.EnvironmentVariables["PYINSTALLER_RESET_ENVIRONMENT"] = "1";
            foreach (string key in new string[] { "_PYI_APPLICATION_HOME_DIR", "_PYI_ARCHIVE_FILE",
                    "_PYI_PARENT_PROCESS_LEVEL", "_PYI_SPLASH_IPC", "_MEIPASS2" })
                launch.EnvironmentVariables.Remove(key);
            Process.Start(launch);
            return 0;
        } catch (Exception err) {
            if (swapped) {
                try { File.Replace(backup, target, null); }
                catch { MessageBox.Show("Запустите резервную копию " + backup, "LumaCue"); }
            }
            MessageBox.Show("Не удалось обновить LumaCue. " + err.Message, "LumaCue");
            return 1;
        }
    }
}

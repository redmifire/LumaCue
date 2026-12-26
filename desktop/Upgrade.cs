using System;
using System.IO;
using System.Diagnostics;
using System.Threading;
using System.Security.Cryptography;
using System.Windows.Forms;
using System.Runtime.InteropServices;

class Upgrade {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern bool SetDllDirectory(string path);

    static void WaitForExit(int pid, string expectedPath) {
        if (pid <= 0) return;
        Process process;
        try { process = Process.GetProcessById(pid); }
        catch (ArgumentException) { return; }
        using (process) {
            if (expectedPath != null) {
                try {
                    if (process.HasExited || !String.Equals(process.MainModule.FileName, expectedPath,
                            StringComparison.OrdinalIgnoreCase)) return;
                } catch (InvalidOperationException) { return; }
                catch (System.ComponentModel.Win32Exception) {
                    if (process.HasExited) return;
                    throw;
                }
            }
            if (!process.WaitForExit(45000)) throw new IOException("Закройте LumaCue.");
        }
    }

    static string Hash(string path) {
        using (var stream = File.OpenRead(path))
        using (var sha = SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "").ToLowerInvariant();
    }

    [STAThread]
    static int Main(string[] args) {
        if (args.Length != 4 && args.Length != 5) return 2;
        var target = Path.GetFullPath(args[1]);
        var file = Path.GetFullPath(args[2]);
        var backup = target + ".bak";
        var folder = Path.GetDirectoryName(target);
        if (!target.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ||
            Path.GetDirectoryName(file) != folder || !Path.GetFileName(file).StartsWith(".lumacue-")
            || !file.EndsWith(".tmp")) return 2;
        bool swapped = false;
        try {
            SetDllDirectory(null);
            WaitForExit(int.Parse(args[0]), null);
            if (args.Length == 5) {
                WaitForExit(int.Parse(args[4]), target);
                var data = Directory.CreateDirectory(Path.Combine(folder, "LumaCue.data"));
                data.Attributes |= FileAttributes.Hidden;
                backup = Path.Combine(data.FullName, Path.GetFileName(target) + ".bak");
            }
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
            using (var started = Process.Start(launch)) {
                if (started.WaitForExit(3000) && started.ExitCode != 0)
                    throw new IOException("Новая версия завершилась с ошибкой при запуске.");
            }
            return 0;
        } catch (Exception err) {
            if (swapped) {
                try { File.Replace(backup, target, null); }
                catch { MessageBox.Show("Запустите резервную копию " + backup, "LumaCue"); }
            }
            MessageBox.Show("Не удалось обновить LumaCue. " + err.Message, "LumaCue");
            return 1;
        } finally {
            if (!swapped) {
                try { File.Delete(file); }
                catch (IOException) {}
                catch (UnauthorizedAccessException) {}
            }
        }
    }
}

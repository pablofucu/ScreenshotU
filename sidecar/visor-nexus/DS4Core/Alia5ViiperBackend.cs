// EmuCores, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using DS4WinWPF.DS4Forms;
using Nexus.Viiper;

namespace DS4Windows;

internal static class Alia5ViiperBackend
{
    internal static bool Enabled => true;
    internal const int ApiPort = 32442, UsbPort = 32441;
    internal static string Root => Path.Combine(NexusIdentity.ConfigDirectory, "Alia5VIIPER");
    internal static string Executable => Path.Combine(Root, "viiper.exe");
    internal static string KeyPath => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "VIIPER", "viiper.key.txt");
    internal static string SetupLog => Path.Combine(Root, "setup.log");
    private static string Receipt => Path.Combine(Root, "release.json");
    private static readonly object CacheGate = new(), ServerGate = new(), LogGate = new();
    private static readonly SemaphoreSlim Inspection = new(1, 1);
    private static Process ownedServer;
    private static string serverFailure;
    private static DateTime lastStatus;
    private static ViiperPrerequisiteStatus cached;
    private static int installing, scheduledCheck;
    internal static bool IsInstalling => Volatile.Read(ref installing) != 0;
    private static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(90) };
    private const string UsbipUrl = "https://github.com/vadimgrn/usbip-win2/releases/download/v.0.9.8.1/USBip-0.9.8.1-x64.exe";
    private const string UsbipHash = "38CAD6D4432B52D5BB9409D9AD03B72FDFFC4ADA4CD3A48FBECA1A2752A8518A";
    private sealed record Outcome(string Message, bool Ready, bool Restart);
    internal sealed record HeadlessSetupOutcome(bool Ok, bool Ready, bool RestartRequired, string Message);

    internal static string InstalledVersionTag()
    {
        try
        {
            if (!File.Exists(Receipt)) return "";
            var release = JsonSerializer.Deserialize<UpstreamRelease>(File.ReadAllText(Receipt));
            return release?.Tag ?? "";
        }
        catch { return ""; }
    }

    internal static string ReadRedactedLog(int maxLines = 160)
    {
        try
        {
            if (!File.Exists(SetupLog)) return "";
            string key = "";
            try { if (File.Exists(KeyPath)) key = File.ReadAllText(KeyPath).Trim(); } catch { }
            var allLines = File.ReadAllLines(SetupLog);
            int take = Math.Clamp(maxLines, 10, 500);
            var slice = allLines.Length > take ? allLines[^take..] : allLines;
            var sb = new System.Text.StringBuilder();
            foreach (var raw in slice)
            {
                string line = raw ?? "";
                if (key.Length > 0) line = line.Replace(key, "[redacted]");
                sb.AppendLine(line);
            }
            return sb.ToString();
        }
        catch (Exception ex)
        {
            return "No se pudo leer setup.log: " + ex.Message;
        }
    }

    internal static void Log(string message)
    {
        try
        {
            lock (LogGate)
            {
                Directory.CreateDirectory(Root);
                if (File.Exists(SetupLog) && new FileInfo(SetupLog).Length > 256 * 1024) File.Move(SetupLog, SetupLog + ".previous", true);
                File.AppendAllText(SetupLog, DateTimeOffset.Now.ToString("O") + " " + message.Replace('\r', ' ').Replace('\n', ' ') + Environment.NewLine);
            }
        }
        catch { }
    }
    internal static bool Verified()
    {
        try
        {
            var release = JsonSerializer.Deserialize<UpstreamRelease>(File.ReadAllText(Receipt));
            if (release == null || release.Download.Host != "github.com" || !release.Download.AbsolutePath.StartsWith("/Alia5/VIIPER/releases/download/", StringComparison.Ordinal)) return false;
            // No async-over-sync: this method is also reachable through legacy synchronous status callers.
            UpstreamReleases.Verify(Executable, release);
            return true;
        }
        catch { return false; }
    }
    private static bool Matches(UpstreamRelease release)
    {
        try { UpstreamReleases.Verify(Executable, release); return true; } catch { return false; }
    }
    internal static bool StartServer()
    {
        lock (ServerGate)
        {
            if (!Verified()) return false;
            if (ownedServer != null && !ownedServer.HasExited) return true;
            ownedServer?.Dispose(); serverFailure = null;
            Directory.CreateDirectory(Root);
            string config = Path.Combine(Root, "server.json");
            if (!File.Exists(config)) File.WriteAllText(config, "{}");
            var start = new ProcessStartInfo(Executable) { UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = Root,
                RedirectStandardError = true, RedirectStandardOutput = true };
            foreach (string arg in ServerLaunch.Arguments(config, ApiPort, UsbPort)) start.ArgumentList.Add(arg);
            foreach (string name in start.Environment.Keys.Where(x => x.StartsWith("VIIPER_", StringComparison.OrdinalIgnoreCase)).ToArray()) start.Environment.Remove(name);
            ownedServer = new Process { StartInfo = start };
            ownedServer.OutputDataReceived += (_, _) => { }; // Drain, never record generated-key stdout.
            ownedServer.ErrorDataReceived += (_, e) =>
            {
                if (string.IsNullOrWhiteSpace(e.Data)) return;
                string text = e.Data.Length > 600 ? e.Data[..600] : e.Data;
                try { string key = File.ReadAllText(KeyPath).Trim(); if (key.Length > 0) text = text.Replace(key, "[redacted]"); } catch { }
                serverFailure = text; Log("VIIPER stderr: " + text);
            };
            if (!ownedServer.Start()) return false;
            ownedServer.BeginOutputReadLine(); ownedServer.BeginErrorReadLine();
            Log("Launched verified VIIPER pid=" + ownedServer.Id + " command=server API=127.0.0.1:" + ApiPort + " USB=127.0.0.1:" + UsbPort + ". Waiting for its authenticated response.");
            return true;
        }
    }
    internal static void StopOwnedServer()
    {
        lock (ServerGate)
        {
            try { if (ownedServer != null && !ownedServer.HasExited) { ownedServer.Kill(); ownedServer.WaitForExit(3000); } }
            catch (InvalidOperationException) { }
            finally { ownedServer?.Dispose(); ownedServer = null; Invalidate(); }
        }
    }
    private static void Invalidate() { lock (CacheGate) cached = null; }
    private static ViiperPrerequisiteStatus Snapshot(string message) => new() { ViiperPath = Executable, CheckMessage = message, ServerProbeMessage = message, SetupScriptFound = true };

    internal static ViiperPrerequisiteStatus Status(bool start = false)
    {
        // WPF callers only receive cached state. Process/network/WMI probes never run on the dispatcher.
        if (SynchronizationContext.Current != null)
        {
            if (!IsInstalling && Interlocked.CompareExchange(ref scheduledCheck, 1, 0) == 0)
                _ = Task.Run(() => { try { InspectStatus(start); } finally { Interlocked.Exchange(ref scheduledCheck, 0); ViiperSetupManager.NotifyAlia5StatusChanged(); } });
            lock (CacheGate) return cached ?? Snapshot("Checking VIIPER. Open Controller and Driver Setup for progress.");
        }
        if (IsInstalling) { lock (CacheGate) return cached ?? Snapshot("Driver setup is in progress."); }
        return InspectStatus(start);
    }
    private static ViiperPrerequisiteStatus InspectStatus(bool start)
    {
        if (!Inspection.Wait(TimeSpan.FromSeconds(12))) return Snapshot("Another driver check is still finishing. Retry setup shortly.");
        try
        {
            lock (CacheGate) { if (!start && cached != null && DateTime.UtcNow - lastStatus < TimeSpan.FromSeconds(2)) return cached; }
            Alia5SetupResume.ReadAndRefresh();
            bool reboot = Alia5SetupResume.RestartPending, verified = Verified();
            var citrix = ViiperSetupManager.EvaluateCitrixUsbMonitorConflict();
            string usbip = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "USBip", "usbip.exe");
            var fileInfo = File.Exists(usbip) ? FileVersionInfo.GetVersionInfo(usbip) : null;
            string usbVersion = fileInfo == null ? null : new Version(fileInfo.FileMajorPart, fileInfo.FileMinorPart, fileInfo.FileBuildPart, fileInfo.FilePrivatePart).ToString();
            bool usbInstalled = Version.TryParse(usbVersion, out var parsed) && parsed >= new Version(0, 9, 8, 1);
            bool usbReady = false; string usbError = null;
            if (usbInstalled && !reboot)
            {
                try
                {
                    using var probe = Process.Start(new ProcessStartInfo(usbip, "port") { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true });
                    var stdout = probe.StandardOutput.ReadToEndAsync(); var stderr = probe.StandardError.ReadToEndAsync();
                    usbReady = probe.WaitForExit(1500) && probe.ExitCode == 0;
                    if (!probe.HasExited) { probe.Kill(); usbError = "USBIP port check timed out."; }
                    else if (!usbReady) usbError = "USBIP port check returned exit code " + probe.ExitCode + ".";
                }
                catch (Exception e) { usbError = "USBIP port check failed: " + e.GetType().Name + "."; }
            }
            bool running = false; string error = null;
            if (start && verified && usbReady && !citrix.Conflict && !reboot) StartServer();
            if (verified && !reboot)
            {
                var timer = Stopwatch.StartNew();
                do
                {
                    try
                    {
                        if (!File.Exists(KeyPath)) throw new IOException("VIIPER has not created its authentication key yet.");
                        string version = Alia5Connection.Probe(File.ReadAllText(KeyPath).Trim(), ApiPort);
                        running = Version.TryParse(version.TrimStart('v').Split('-')[0], out var serverVersion) && serverVersion >= new Version(0, 9, 0);
                        error = running ? null : "The Alia5 VIIPER server has an unsupported version.";
                        if (running) break;
                    }
                    catch (SocketException e) { error = "VIIPER connection to 127.0.0.1:" + ApiPort + " failed: " + e.SocketErrorCode + " (Windows/socket error " + e.NativeErrorCode + "). " + e.Message; }
                    catch (Exception e) { error = "VIIPER connection check failed: " + e.GetType().Name + ": " + e.Message; }
                    lock (ServerGate)
                    {
                        if (ownedServer != null && ownedServer.HasExited)
                        {
                            error = "VIIPER exited with code " + ownedServer.ExitCode + ". " + (serverFailure ?? "Open the setup log for details."); break;
                        }
                    }
                    if (!start || timer.ElapsedMilliseconds >= 5000 || !usbReady || citrix.Conflict) break;
                    Thread.Sleep(125);
                } while (timer.ElapsedMilliseconds < 5000);
            }
            if (!running && error != null) Log(error);
            var status = new ViiperPrerequisiteStatus {
                RestartRequired = reboot, ViiperInstalled = File.Exists(Executable), ViiperPackageCurrent = verified, ViiperPath = Executable,
                ServerRunning = running, ServerProbeMessage = error, ViiperStartupTaskReady = true,
                UsbipPath = usbip, UsbipVersion = usbVersion, UsbipInstalled = usbInstalled,
                UsbipExecutableSafe = usbInstalled, UsbipDriverFilesSafe = usbInstalled, UsbipProbeMessage = usbError,
                UsbipRuntimeReady = usbReady, UsbipRebootOrRepairRequired = usbInstalled && !usbReady,
                CitrixUsbMonitorConflict = citrix.Conflict, CitrixUsbMonitorConflictMessage = citrix.Message, SetupScriptFound = true
            };
            lock (CacheGate) { cached = status; lastStatus = DateTime.UtcNow; }
            return status;
        }
        catch (Exception e) { Log("Readiness check failed: " + e); return Snapshot("Setup check failed: " + e.Message); }
        finally { Inspection.Release(); }
    }

    private static MessageBoxResult Ask(Window owner, string message, string title, MessageBoxButton buttons, MessageBoxImage icon) =>
        owner?.IsLoaded == true ? NexusDialog.Show(owner, message, title, buttons, icon) : MessageBox.Show(message, title, buttons, icon);
    internal static bool Ensure(Window owner, bool force = false)
    {
        if (IsInstalling) return false;
        if (!force)
        {
            lock (CacheGate) { if (cached?.Ready == true && !Alia5SetupResume.HasPending) return true; }
            // Ordinary launches warm/check the broker in the background.
            // Only an actual saved setup checkpoint opens the resume UI.
            if (!Alia5SetupResume.HasPending)
            {
                _ = Task.Run(() => { try { InspectStatus(true); } finally { ViiperSetupManager.NotifyAlia5StatusChanged(); } });
                return false;
            }
            return Resume(owner);
        }
        if (Ask(owner, "Check the latest stable Alia5 VIIPER release, verify the installed copy, and finish any missing USBIP setup? A restart will be required if the Windows installer reports one.",
            "Set Up Alia5 VIIPER", MessageBoxButton.OKCancel, MessageBoxImage.Information) != MessageBoxResult.OK) return false;
        return Install(owner);
    }
    private static bool Run(Window owner, Func<CancellationToken, IProgress<string>, Task<Outcome>> action)
    {
        if (Interlocked.CompareExchange(ref installing, 1, 0) != 0) return false;
        try
        {
            var result = PortableRepairProgress.Run(owner, "Preparing driver setup…", action);
            if (result.Restart)
            {
                if (Ask(owner, result.Message + "\n\nRestart Windows to continue setup. Nexus will reopen at the driver step after sign-in. Save your work before choosing Yes. Restart now?",
                    "Restart Required", MessageBoxButton.YesNo, MessageBoxImage.Warning) == MessageBoxResult.Yes) Alia5SetupResume.RestartWindows();
            }
            else NexusMessageWindow.Show(owner, "Driver Setup", result.Message, result.Ready ? null : SetupLog);
            return result.Ready;
        }
        catch (OperationCanceledException) { Log("Setup cancelled before the next installer action."); return false; }
        catch (Exception e) { Log("Setup failed: " + e); NexusMessageWindow.Show(owner, "Driver Setup Could Not Finish", e.Message, SetupLog); return false; }
        finally { Interlocked.Exchange(ref installing, 0); Invalidate(); ViiperSetupManager.NotifyAlia5StatusChanged(); }
    }
    private static Outcome RestartOutcome() => new("Driver setup is saved. A Windows restart is required before continuing.", false, true);
    private static void CheckConflict()
    {
        var guard = ViiperSetupManager.EvaluateCitrixUsbMonitorConflict();
        if (guard.Conflict) throw new IOException(guard.Message);
    }
    internal static bool Resume(Window owner) => Run(owner, async (token, progress) =>
    {
        progress.Report("Resuming setup: checking the Windows restart and installed drivers…");
        Alia5SetupResume.ReadAndRefresh();
        if (Alia5SetupResume.RestartPending) return RestartOutcome();
        CheckConflict(); token.ThrowIfCancellationRequested();
        progress.Report("Starting and checking the installed Alia5 VIIPER server…");
        var status = InspectStatus(true);
        if (status.Ready)
        {
            Alia5SetupResume.Complete();
            return new Outcome("Setup resumed successfully. VIIPER and USBIP are ready. Continue to connect and test your controller.", true, false);
        }
        Alia5SetupResume.NeedsVerification();
        await Task.CompletedTask;
        return new Outcome(status.DisplayText + "\n\nNo installer was downloaded again. Use Check Latest / Set Up to repair a missing component, or open the setup log for the server error.", false, false);
    });
    internal static bool Install(Window owner) => Run(owner, async (token, progress) =>
    {
        progress.Report("Checking saved setup and the Windows restart…");
        Alia5SetupResume.ReadAndRefresh();
        if (Alia5SetupResume.RestartPending) return RestartOutcome();
        CheckConflict();
        progress.Report("Checking GitHub for the latest stable Alia5 VIIPER release…");
        UpstreamRelease release = await UpstreamReleases.CheckAsync(Http, token).ConfigureAwait(false);
        Directory.CreateDirectory(Root);
        if (!Matches(release))
        {
            string stage = Path.Combine(Root, Guid.NewGuid().ToString("N") + ".exe");
            try
            {
                await Download(release.Download, stage, release.Size, token, progress, "VIIPER " + release.Tag).ConfigureAwait(false);
                progress.Report("Verifying VIIPER " + release.Tag + "…");
                await UpstreamReleases.VerifyAsync(stage, release, token).ConfigureAwait(false);
                token.ThrowIfCancellationRequested();
                Alia5SetupResume.Begin("VIIPER"); StopOwnedServer(); File.Move(stage, Executable, true);
            }
            finally { if (File.Exists(stage)) File.Delete(stage); }
        }
        else progress.Report("The installed VIIPER " + release.Tag + " is already verified. Checking USBIP…");
        Alia5SetupResume.Begin("VIIPER");
        string tempReceipt = Receipt + ".tmp"; File.WriteAllText(tempReceipt, JsonSerializer.Serialize(release)); File.Move(tempReceipt, Receipt, true); Invalidate();
        var before = InspectStatus(false);
        if (!before.UsbipInstalled)
        {
            Alia5SetupResume.Begin("USBIP");
            string file = Path.Combine(Root, Guid.NewGuid().ToString("N") + ".exe");
            try
            {
                await Download(new Uri(UsbipUrl), file, 26083632, token, progress, "USBIP 0.9.8.1").ConfigureAwait(false);
                bool restart = await ExecuteInstaller(file, UsbipHash, "USBIP", token, progress, "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RESTARTEXITCODE=3010").ConfigureAwait(false);
                if (restart) return RestartOutcome();
            }
            finally { if (File.Exists(file)) File.Delete(file); }
        }
        progress.Report("Waiting for Alia5 VIIPER to start and respond…"); Invalidate();
        var ready = InspectStatus(true);
        if (ready.Ready) Alia5SetupResume.Complete(); else Alia5SetupResume.NeedsVerification();
        return new Outcome(release.Tag + " is verified.\n\n" + (ready.Ready ? "VIIPER and USBIP are ready. Continue to connect and test your controller." : ready.DisplayText + "\nOpen the setup log for details."), ready.Ready, false);
    });

    internal static bool InstallOptional(Window owner, string component) => Run(owner, async (token, progress) =>
    {
        progress.Report("Checking the latest stable " + component + " Windows x64 installer…");
        using var request = new HttpRequestMessage(HttpMethod.Get, "https://api.github.com/repos/" + OptionalDriverReleases.Repository(component) + "/releases/latest");
        request.Headers.UserAgent.ParseAdd("DS4Windows-Nexus/1.0");
        using var response = await Http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false); response.EnsureSuccessStatusCode();
        using var body = new MemoryStream();
        await using (var input = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false))
        {
            byte[] buffer = new byte[8192]; int n;
            while ((n = await input.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
            { if (body.Length + n > 1024 * 1024) throw new InvalidDataException("Driver release response is too large."); body.Write(buffer, 0, n); }
        }
        var release = OptionalDriverReleases.Parse(component, System.Text.Encoding.UTF8.GetString(body.ToArray()));
        Directory.CreateDirectory(Root);
        string file = Path.Combine(Root, Guid.NewGuid().ToString("N") + Path.GetExtension(release.Name));
        try
        {
            await Download(release.Download, file, release.Size, token, progress, component + " " + release.Tag).ConfigureAwait(false);
            Alia5SetupResume.Begin(component);
            if (await ExecuteInstaller(file, release.Sha256, component, token, progress).ConfigureAwait(false)) return RestartOutcome();
            progress.Report("Checking " + component + " installation…");
            if (component == "HidHide") Global.RefreshHidHideInfo(); else Global.RefreshFakerInputInfo();
            bool detected = component == "HidHide" ? Global.IsHidHideInstalled() : Global.IsFakerInputInstalled();
            var status = InspectStatus(true);
            if (status.RestartRequired) return RestartOutcome();
            if (detected && status.Ready) Alia5SetupResume.Complete(); else Alia5SetupResume.NeedsVerification();
            return new Outcome(component + " " + release.Tag + (detected ? " is installed. Refresh setup and test your controller settings." : " installer finished, but Windows has not confirmed it yet. Refresh setup or restart Windows before retrying."), detected && status.Ready, false);
        }
        finally { if (File.Exists(file)) File.Delete(file); }
    });
    private static async Task<bool> ExecuteInstaller(string file, string expectedHash, string component, CancellationToken token, IProgress<string> progress, string arguments = null)
    {
        progress.Report("Verifying " + component + " installer…");
        await using var pin = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read);
        if (!CryptographicOperations.FixedTimeEquals(await SHA256.HashDataAsync(pin, token).ConfigureAwait(false), Convert.FromHexString(expectedHash)))
            throw new InvalidDataException(component + " installer checksum mismatch. Nothing was executed.");
        token.ThrowIfCancellationRequested();
        progress.Report("Installing " + component + ". Approve the Windows prompt and finish its installer. Once installation starts, cancellation waits for it to finish.");
        string executable = file;
        if (Path.GetExtension(file).Equals(".msi", StringComparison.OrdinalIgnoreCase))
        { executable = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), "msiexec.exe"); arguments = "/i \"" + file + "\" /norestart"; }
        using var process = Process.Start(new ProcessStartInfo(executable, arguments ?? "/norestart") { UseShellExecute = true, Verb = "runas" })
            ?? throw new IOException("Windows did not start the " + component + " installer.");
        await process.WaitForExitAsync().ConfigureAwait(false);
        Log(component + " installer exit code " + process.ExitCode + ".");
        if (process.ExitCode is 3010 or 1641) { Alia5SetupResume.RequireRestart(component); Invalidate(); return true; }
        if (process.ExitCode == 1602) throw new OperationCanceledException(component + " installation was cancelled.");
        if (process.ExitCode != 0) throw new IOException(component + " setup returned exit code " + process.ExitCode + ".");
        Invalidate(); return false;
    }
    internal static async Task<HeadlessSetupOutcome> RunHeadlessInstallAsync(Action<string, int?> report, CancellationToken token)
    {
        if (Interlocked.CompareExchange(ref installing, 1, 0) != 0)
            return new HeadlessSetupOutcome(false, false, false, "Ya hay una instalación de drivers en curso.");
        var progress = new Progress<string>(msg => report?.Invoke(msg, ParsePercent(msg)));
        try
        {
            report?.Invoke("Comprobando checkpoint y conflictos del sistema…", 5);
            Alia5SetupResume.ReadAndRefresh();
            if (Alia5SetupResume.RestartPending)
                return new HeadlessSetupOutcome(false, false, true, "Hay un reinicio de Windows pendiente antes de continuar.");
            CheckConflict();

            report?.Invoke("Consultando la última versión estable de Alia5 VIIPER…", 10);
            UpstreamRelease release = await UpstreamReleases.CheckAsync(Http, token).ConfigureAwait(false);
            Directory.CreateDirectory(Root);
            if (!Matches(release))
            {
                string stage = Path.Combine(Root, Guid.NewGuid().ToString("N") + ".exe");
                try
                {
                    await Download(release.Download, stage, release.Size, token, progress, "VIIPER " + release.Tag).ConfigureAwait(false);
                    report?.Invoke("Verificando firma SHA-256 de VIIPER " + release.Tag + "…", 45);
                    await UpstreamReleases.VerifyAsync(stage, release, token).ConfigureAwait(false);
                    token.ThrowIfCancellationRequested();
                    Alia5SetupResume.Begin("VIIPER"); StopOwnedServer(); File.Move(stage, Executable, true);
                }
                finally { if (File.Exists(stage)) File.Delete(stage); }
            }
            else
            {
                report?.Invoke("Alia5 VIIPER " + release.Tag + " ya está verificado. Comprobando usbip-win2…", 48);
            }

            Alia5SetupResume.Begin("VIIPER");
            string tempReceipt = Receipt + ".tmp";
            File.WriteAllText(tempReceipt, JsonSerializer.Serialize(release));
            File.Move(tempReceipt, Receipt, true);
            Invalidate();

            var before = InspectStatus(false);
            if (!before.UsbipInstalled)
            {
                Alia5SetupResume.Begin("USBIP");
                string file = Path.Combine(Root, Guid.NewGuid().ToString("N") + ".exe");
                try
                {
                    report?.Invoke("Descargando usbip-win2 0.9.8.1…", 52);
                    await Download(new Uri(UsbipUrl), file, 26083632, token, progress, "USBIP 0.9.8.1").ConfigureAwait(false);
                    report?.Invoke("Instalando usbip-win2 (acepta el permiso de Windows)…", 78);
                    bool restart = await ExecuteInstaller(file, UsbipHash, "USBIP", token, progress, "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /RESTARTEXITCODE=3010").ConfigureAwait(false);
                    if (restart)
                    {
                        report?.Invoke("usbip-win2 instalado. Falta reiniciar Windows.", 85);
                        return new HeadlessSetupOutcome(true, false, true, "usbip-win2 instalado. Reinicia Windows para activarlo; Visor reanudará la verificación al volver.");
                    }
                }
                finally { if (File.Exists(file)) File.Delete(file); }
            }

            report?.Invoke("Arrancando y verificando el servidor Alia5 VIIPER…", 92);
            Invalidate();
            var ready = InspectStatus(true);
            if (ready.Ready) Alia5SetupResume.Complete(); else Alia5SetupResume.NeedsVerification();
            report?.Invoke(ready.Ready ? "VIIPER y usbip-win2 listos." : ready.DisplayText, ready.Ready ? 100 : 95);
            return new HeadlessSetupOutcome(ready.Ready, ready.Ready, ready.RestartRequired,
                ready.Ready
                    ? $"Alia5 VIIPER {release.Tag} y usbip-win2 verificados y activos."
                    : ready.DisplayText);
        }
        catch (OperationCanceledException)
        {
            Log("Headless setup cancelled.");
            return new HeadlessSetupOutcome(false, false, false, "Instalación cancelada por el usuario.");
        }
        catch (Exception e)
        {
            Log("Headless setup failed: " + e);
            return new HeadlessSetupOutcome(false, false, false, e.Message);
        }
        finally
        {
            Interlocked.Exchange(ref installing, 0);
            Invalidate();
            ViiperSetupManager.NotifyAlia5StatusChanged();
        }
    }

    internal static async Task<HeadlessSetupOutcome> RunHeadlessResumeAsync(Action<string, int?> report, CancellationToken token)
    {
        if (Interlocked.CompareExchange(ref installing, 1, 0) != 0)
            return new HeadlessSetupOutcome(false, false, false, "Ya hay una operación de drivers en curso.");
        try
        {
            report?.Invoke("Comprobando reinicio de Windows y drivers instalados…", 25);
            Alia5SetupResume.ReadAndRefresh();
            if (Alia5SetupResume.RestartPending)
                return new HeadlessSetupOutcome(false, false, true, "Windows aún no se ha reiniciado desde la instalación de usbip-win2.");
            CheckConflict();
            token.ThrowIfCancellationRequested();

            report?.Invoke("Arrancando y comprobando Alia5 VIIPER…", 65);
            Invalidate();
            var status = await Task.Run(() => InspectStatus(true), token).ConfigureAwait(false);
            if (status.Ready)
            {
                Alia5SetupResume.Complete();
                report?.Invoke("Verificación completada. Todo listo.", 100);
                return new HeadlessSetupOutcome(true, true, false, "Reanudación completada: VIIPER y usbip-win2 están listos.");
            }
            Alia5SetupResume.NeedsVerification();
            report?.Invoke(status.DisplayText, 90);
            return new HeadlessSetupOutcome(false, false, status.RestartRequired, status.DisplayText);
        }
        catch (Exception e)
        {
            Log("Headless resume failed: " + e);
            return new HeadlessSetupOutcome(false, false, false, e.Message);
        }
        finally
        {
            Interlocked.Exchange(ref installing, 0);
            Invalidate();
            ViiperSetupManager.NotifyAlia5StatusChanged();
        }
    }

    internal static async Task<HeadlessSetupOutcome> RunHeadlessInstallOptionalAsync(string component, Action<string, int?> report, CancellationToken token)
    {
        if (component != "HidHide" && component != "FakerInput")
            return new HeadlessSetupOutcome(false, false, false, "Componente opcional no reconocido: " + component);
        if (Interlocked.CompareExchange(ref installing, 1, 0) != 0)
            return new HeadlessSetupOutcome(false, false, false, "Ya hay una instalación de drivers en curso.");
        var progress = new Progress<string>(msg => report?.Invoke(msg, ParsePercent(msg)));
        try
        {
            report?.Invoke($"Consultando la última versión estable de {component}…", 10);
            using var request = new HttpRequestMessage(HttpMethod.Get, "https://api.github.com/repos/" + OptionalDriverReleases.Repository(component) + "/releases/latest");
            request.Headers.UserAgent.ParseAdd("DS4Windows-Nexus/1.0");
            using var response = await Http.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false);
            response.EnsureSuccessStatusCode();
            using var body = new MemoryStream();
            await using (var input = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false))
            {
                byte[] buffer = new byte[8192]; int n;
                while ((n = await input.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
                {
                    if (body.Length + n > 1024 * 1024) throw new InvalidDataException("Respuesta demasiado grande.");
                    body.Write(buffer, 0, n);
                }
            }
            var release = OptionalDriverReleases.Parse(component, System.Text.Encoding.UTF8.GetString(body.ToArray()));
            Directory.CreateDirectory(Root);
            string file = Path.Combine(Root, Guid.NewGuid().ToString("N") + Path.GetExtension(release.Name));
            try
            {
                await Download(release.Download, file, release.Size, token, progress, component + " " + release.Tag).ConfigureAwait(false);
                Alia5SetupResume.Begin(component);
                report?.Invoke($"Instalando {component} {release.Tag} (acepta el permiso de Windows)…", 75);
                if (await ExecuteInstaller(file, release.Sha256, component, token, progress).ConfigureAwait(false))
                {
                    report?.Invoke($"{component} instalado. Falta reiniciar Windows.", 90);
                    return new HeadlessSetupOutcome(true, false, true, $"{component} {release.Tag} instalado. Reinicia Windows para activarlo.");
                }
                report?.Invoke($"Comprobando instalación de {component}…", 92);
                if (component == "HidHide") Global.RefreshHidHideInfo(); else Global.RefreshFakerInputInfo();
                bool detected = component == "HidHide" ? Global.IsHidHideInstalled() : Global.IsFakerInputInstalled();
                var status = InspectStatus(true);
                if (status.RestartRequired)
                    return new HeadlessSetupOutcome(true, false, true, $"{component} necesita reiniciar Windows para terminar.");
                if (detected && status.Ready) Alia5SetupResume.Complete(); else Alia5SetupResume.NeedsVerification();
                report?.Invoke(detected ? $"{component} {release.Tag} instalado." : $"{component} instalado; refresca o reinicia si Windows aún no lo detecta.", 100);
                return new HeadlessSetupOutcome(detected, detected && status.Ready, false,
                    detected
                        ? $"{component} {release.Tag} instalado y detectado por Windows."
                        : $"El instalador de {component} {release.Tag} terminó, pero Windows aún no lo confirma. Prueba a comprobar de nuevo o reiniciar.");
            }
            finally { if (File.Exists(file)) File.Delete(file); }
        }
        catch (OperationCanceledException)
        {
            return new HeadlessSetupOutcome(false, false, false, $"Instalación de {component} cancelada.");
        }
        catch (Exception e)
        {
            Log($"Optional {component} install failed: " + e);
            return new HeadlessSetupOutcome(false, false, false, e.Message);
        }
        finally
        {
            Interlocked.Exchange(ref installing, 0);
            Invalidate();
            ViiperSetupManager.NotifyAlia5StatusChanged();
        }
    }

    internal static HeadlessSetupOutcome RepairBroker(Action<string, int?> report)
    {
        if (Interlocked.CompareExchange(ref installing, 1, 0) != 0)
            return new HeadlessSetupOutcome(false, false, false, "Ya hay una operación de drivers en curso.");
        try
        {
            report?.Invoke("Deteniendo el broker VIIPER actual…", 20);
            StopOwnedServer();
            CheckConflict();

            report?.Invoke("Verificando integridad SHA-256 de viiper.exe…", 45);
            if (!Verified())
            {
                return new HeadlessSetupOutcome(false, false, false,
                    "No se pudo verificar viiper.exe (falta o no coincide con release.json). Usa «Configurar todo» para reinstalarlo.");
            }

            report?.Invoke("Reiniciando y probando el puerto 127.0.0.1:32442…", 75);
            Invalidate();
            var status = InspectStatus(true);
            report?.Invoke(status.Ready ? "Broker VIIPER reparado y activo." : status.DisplayText, 100);
            return new HeadlessSetupOutcome(status.Ready, status.Ready, status.RestartRequired,
                status.Ready ? "Broker VIIPER reiniciado y respondiendo correctamente." : status.DisplayText);
        }
        catch (Exception ex)
        {
            Log("Broker repair failed: " + ex);
            return new HeadlessSetupOutcome(false, false, false, ex.Message);
        }
        finally
        {
            Interlocked.Exchange(ref installing, 0);
            Invalidate();
            ViiperSetupManager.NotifyAlia5StatusChanged();
        }
    }

    private static int? ParsePercent(string msg)
    {
        if (string.IsNullOrEmpty(msg)) return null;
        int idx = msg.LastIndexOf('%');
        if (idx <= 0) return null;
        int start = idx - 1;
        while (start >= 0 && char.IsDigit(msg[start])) start--;
        if (int.TryParse(msg.AsSpan(start + 1, idx - start - 1), out int pct))
            return Math.Clamp(pct, 0, 100);
        return null;
    }

    private static async Task Download(Uri url, string path, long expected, CancellationToken token, IProgress<string> progress, string label)
    {
        using var response = await Http.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, token).ConfigureAwait(false); response.EnsureSuccessStatusCode();
        if (response.RequestMessage.RequestUri.Scheme != "https") throw new InvalidDataException("The download redirected outside HTTPS.");
        await using var input = await response.Content.ReadAsStreamAsync(token).ConfigureAwait(false);
        await using var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None, 81920, true);
        byte[] buffer = new byte[81920]; long total = 0; int n, lastPercent = -1;
        while ((n = await input.ReadAsync(buffer, token).ConfigureAwait(false)) != 0)
        {
            total += n; if (total > expected) throw new InvalidDataException("The download exceeded the published size.");
            await output.WriteAsync(buffer.AsMemory(0, n), token).ConfigureAwait(false);
            int percent = (int)(100 * total / expected);
            if (percent != lastPercent) { progress.Report("Downloading " + label + " — " + percent + "%"); lastPercent = percent; }
        }
        if (total != expected) throw new InvalidDataException("Incomplete download.");
    }
}

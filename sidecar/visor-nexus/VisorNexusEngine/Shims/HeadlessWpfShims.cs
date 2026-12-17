// Headless compatibility shims allowing the DS4Windows Nexus v1.0.2 core engine
// to compile and run cleanly in .NET 10 without WPF (UseWPF=false).
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;

namespace System.Windows
{
    public enum MessageBoxButton
    {
        OK = 0,
        OKCancel = 1,
        YesNoCancel = 3,
        YesNo = 4
    }

    public enum MessageBoxImage
    {
        None = 0,
        Error = 16,
        Hand = 16,
        Stop = 16,
        Question = 32,
        Exclamation = 48,
        Warning = 48,
        Asterisk = 64,
        Information = 64
    }

    public enum MessageBoxResult
    {
        None = 0,
        OK = 1,
        Cancel = 2,
        Yes = 6,
        No = 7
    }

    public enum WindowStartupLocation
    {
        Manual = 0,
        CenterScreen = 1,
        CenterOwner = 2
    }

    public class Window
    {
        public bool IsLoaded => false;
        public Window Owner { get; set; }
        public bool ShowInTaskbar { get; set; }
        public bool Topmost { get; set; }
        public WindowStartupLocation WindowStartupLocation { get; set; }
        public event EventHandler ContentRendered;
        public bool Activate() => false;
        public bool Focus() => false;
        public virtual bool? ShowDialog() => false;
        public virtual void Show() => ContentRendered?.Invoke(this, EventArgs.Empty);
        public virtual void Close() { }
    }

    public class Application
    {
        public static Application Current { get; } = null;
        public Window MainWindow { get; set; }
        public Threading.Dispatcher Dispatcher { get; set; }
        public void Shutdown(int exitCode = 0) { }
    }

    public static class MessageBox
    {
        public static Action<string, string, MessageBoxImage> OnHeadlessMessage { get; set; }

        public static MessageBoxResult Show(string messageBoxText)
            => Show(null, messageBoxText, "VisorNexusEngine", MessageBoxButton.OK, MessageBoxImage.None);

        public static MessageBoxResult Show(string messageBoxText, string caption)
            => Show(null, messageBoxText, caption, MessageBoxButton.OK, MessageBoxImage.None);

        public static MessageBoxResult Show(string messageBoxText, string caption, MessageBoxButton button)
            => Show(null, messageBoxText, caption, button, MessageBoxImage.None);

        public static MessageBoxResult Show(string messageBoxText, string caption, MessageBoxButton button, MessageBoxImage icon)
            => Show(null, messageBoxText, caption, button, icon);

        public static MessageBoxResult Show(Window owner, string messageBoxText, string caption, MessageBoxButton button, MessageBoxImage icon)
        {
            OnHeadlessMessage?.Invoke(caption ?? "VisorNexusEngine", messageBoxText ?? "", icon);
            return button switch
            {
                MessageBoxButton.OK => MessageBoxResult.OK,
                MessageBoxButton.OKCancel => MessageBoxResult.Cancel,
                MessageBoxButton.YesNo => MessageBoxResult.No,
                MessageBoxButton.YesNoCancel => MessageBoxResult.Cancel,
                _ => MessageBoxResult.None
            };
        }
    }
}

namespace System.Windows.Data
{
    public static class BindingOperations
    {
        public static void EnableCollectionSynchronization(IEnumerable collection, object lockObject)
        {
            // Headless engine has no WPF data-binding thread requirement.
        }
    }
}

namespace System.Windows.Threading
{
    public enum DispatcherPriority
    {
        Invalid = -1,
        Inactive = 0,
        SystemIdle = 1,
        ApplicationIdle = 2,
        ContextIdle = 3,
        Background = 4,
        Input = 5,
        Loaded = 6,
        Render = 7,
        DataBind = 8,
        Normal = 9,
        Send = 10
    }

    /// <summary>
    /// Lightweight single-threaded FIFO dispatcher matching the WPF Dispatcher contract
    /// used by ControlService's eventThread without pulling in PresentationCore/WindowsBase.
    /// </summary>
    public sealed class Dispatcher
    {
        [ThreadStatic]
        private static Dispatcher _current;

        private readonly int _ownerThreadId;
        private readonly BlockingCollection<Action> _queue = new();
        private volatile bool _shutdownStarted;
        private volatile bool _shutdownFinished;

        private Dispatcher()
        {
            _ownerThreadId = Environment.CurrentManagedThreadId;
        }

        public static Dispatcher CurrentDispatcher => _current ??= new Dispatcher();

        public bool HasShutdownStarted => _shutdownStarted;
        public bool HasShutdownFinished => _shutdownFinished;

        public bool CheckAccess() => Environment.CurrentManagedThreadId == _ownerThreadId;

        public static void Run()
        {
            Dispatcher d = CurrentDispatcher;
            try
            {
                foreach (Action work in d._queue.GetConsumingEnumerable())
                {
                    try { work(); }
                    catch (Exception ex)
                    {
                        DS4Windows.AppLogger.LogToGui($"[Dispatcher] Unhandled work error: {ex.Message}", true);
                    }
                }
            }
            finally
            {
                d._shutdownFinished = true;
            }
        }

        public void BeginInvoke(Action action) => BeginInvoke(action, DispatcherPriority.Normal);

        public void BeginInvoke(Action action, DispatcherPriority priority)
        {
            if (action == null || _shutdownStarted || _shutdownFinished) return;
            try { _queue.Add(action); }
            catch (ObjectDisposedException) { }
            catch (InvalidOperationException) { }
        }

        public void Invoke(Action action) => Invoke(action, DispatcherPriority.Normal);

        public void Invoke(Action action, DispatcherPriority priority)
        {
            if (action == null) return;
            if (CheckAccess())
            {
                action();
                return;
            }
            if (_shutdownStarted || _shutdownFinished) return;

            Exception captured = null;
            using ManualResetEventSlim done = new(false);
            try
            {
                _queue.Add(() =>
                {
                    try { action(); }
                    catch (Exception ex) { captured = ex; }
                    finally { done.Set(); }
                });
            }
            catch (ObjectDisposedException) { return; }
            catch (InvalidOperationException) { return; }

            done.Wait();
            if (captured != null) throw captured;
        }

        public T Invoke<T>(Func<T> callback, DispatcherPriority priority = DispatcherPriority.Normal)
        {
            if (callback == null) return default;
            if (CheckAccess()) return callback();
            if (_shutdownStarted || _shutdownFinished) return default;

            T result = default;
            Invoke(() => { result = callback(); }, priority);
            return result;
        }

        public void InvokeShutdown()
        {
            if (_shutdownStarted) return;
            _shutdownStarted = true;
            try { _queue.CompleteAdding(); }
            catch (ObjectDisposedException) { }
        }
    }
}

namespace System.Windows.Input
{
    // Standard WPF Key enum values matching KeyInterop virtual-key mappings.
    public enum Key
    {
        None = 0, Cancel = 1, Back = 2, Tab = 3, LineFeed = 4, Clear = 5, Return = 6, Enter = 6,
        Pause = 7, Capital = 8, CapsLock = 8, KanaMode = 9, HangulMode = 9, JunjaMode = 10,
        FinalMode = 11, HanjaMode = 12, KanjiMode = 12, Escape = 13, ImeConvert = 14,
        ImeNonConvert = 15, ImeAccept = 16, ImeModeChange = 17, Space = 18, Prior = 19, PageUp = 19,
        Next = 20, PageDown = 20, End = 21, Home = 22, Left = 23, Up = 24, Right = 25, Down = 26,
        Select = 27, Print = 28, Execute = 29, Snapshot = 30, PrintScreen = 30, Insert = 31,
        Delete = 32, Help = 33,
        D0 = 34, D1 = 35, D2 = 36, D3 = 37, D4 = 38, D5 = 39, D6 = 40, D7 = 41, D8 = 42, D9 = 43,
        A = 44, B = 45, C = 46, D = 47, E = 48, F = 49, G = 50, H = 51, I = 52, J = 53,
        K = 54, L = 55, M = 56, N = 57, O = 58, P = 59, Q = 60, R = 61, S = 62, T = 63,
        U = 64, V = 65, W = 66, X = 67, Y = 68, Z = 69,
        LWin = 70, RWin = 71, Apps = 72, Sleep = 73,
        NumPad0 = 74, NumPad1 = 75, NumPad2 = 76, NumPad3 = 77, NumPad4 = 78,
        NumPad5 = 79, NumPad6 = 80, NumPad7 = 81, NumPad8 = 82, NumPad9 = 83,
        Multiply = 84, Add = 85, Separator = 86, Subtract = 87, Decimal = 88, Divide = 89,
        F1 = 90, F2 = 91, F3 = 92, F4 = 93, F5 = 94, F6 = 95, F7 = 96, F8 = 97,
        F9 = 98, F10 = 99, F11 = 100, F12 = 101, F13 = 102, F14 = 103, F15 = 104, F16 = 105,
        F17 = 106, F18 = 107, F19 = 108, F20 = 109, F21 = 110, F22 = 111, F23 = 112, F24 = 113,
        NumLock = 114, Scroll = 115,
        LeftShift = 116, RightShift = 117, LeftCtrl = 118, RightCtrl = 119, LeftAlt = 120, RightAlt = 121,
        BrowserBack = 122, BrowserForward = 123, BrowserRefresh = 124, BrowserStop = 125,
        BrowserSearch = 126, BrowserFavorites = 127, BrowserHome = 128,
        VolumeMute = 129, VolumeDown = 130, VolumeUp = 131,
        MediaNextTrack = 132, MediaPreviousTrack = 133, MediaStop = 134, MediaPlayPause = 135,
        LaunchMail = 136, SelectMedia = 137, LaunchApplication1 = 138, LaunchApplication2 = 139,
        Oem1 = 140, OemSemicolon = 140, OemPlus = 141, OemComma = 142, OemMinus = 143,
        OemPeriod = 144, Oem2 = 145, OemQuestion = 145, Oem3 = 146, OemTilde = 146,
        AbntC1 = 147, AbntC2 = 148,
        Oem4 = 149, OemOpenBrackets = 149, Oem5 = 150, OemPipe = 150,
        Oem6 = 151, OemCloseBrackets = 151, Oem7 = 152, OemQuotes = 152,
        Oem8 = 153, Oem102 = 154, OemBackslash = 154,
        ImeProcessed = 155, System = 156,
        OemAttn = 157, DbeAlphanumeric = 157, OemFinish = 158, DbeKatakana = 158,
        OemCopy = 159, DbeHiragana = 159, OemAuto = 160, DbeSbcsChar = 160,
        OemEnlw = 161, DbeDbcsChar = 161, OemBackTab = 162, DbeRoman = 162,
        Attn = 163, DbeNoRoman = 163, CrSel = 164, DbeEnterWordRegisterMode = 164,
        ExSel = 165, DbeEnterImeConfigureMode = 165, EraseEof = 166, DbeFlushString = 166,
        Play = 167, DbeCodeInput = 167, Zoom = 168, DbeNoCodeInput = 168,
        NoName = 169, DbeDetermineString = 169, Pa1 = 170, DbeEnterDialogConversionMode = 170,
        OemClear = 171, DeadCharProcessed = 172
    }

    public static class KeyInterop
    {
        private static readonly Dictionary<Key, int> KeyToVk = new()
        {
            [Key.None] = 0x00, [Key.Cancel] = 0x03, [Key.Back] = 0x08, [Key.Tab] = 0x09,
            [Key.Clear] = 0x0C, [Key.Return] = 0x0D, [Key.Pause] = 0x13, [Key.CapsLock] = 0x14,
            [Key.KanaMode] = 0x15, [Key.JunjaMode] = 0x17, [Key.FinalMode] = 0x18, [Key.HanjaMode] = 0x19,
            [Key.Escape] = 0x1B, [Key.ImeConvert] = 0x1C, [Key.ImeNonConvert] = 0x1D,
            [Key.ImeAccept] = 0x1E, [Key.ImeModeChange] = 0x1F, [Key.Space] = 0x20,
            [Key.PageUp] = 0x21, [Key.PageDown] = 0x22, [Key.End] = 0x23, [Key.Home] = 0x24,
            [Key.Left] = 0x25, [Key.Up] = 0x26, [Key.Right] = 0x27, [Key.Down] = 0x28,
            [Key.Select] = 0x29, [Key.Print] = 0x2A, [Key.Execute] = 0x2B, [Key.PrintScreen] = 0x2C,
            [Key.Insert] = 0x2D, [Key.Delete] = 0x2E, [Key.Help] = 0x2F,
            [Key.LWin] = 0x5B, [Key.RWin] = 0x5C, [Key.Apps] = 0x5D, [Key.Sleep] = 0x5F,
            [Key.Multiply] = 0x6A, [Key.Add] = 0x6B, [Key.Separator] = 0x6C,
            [Key.Subtract] = 0x6D, [Key.Decimal] = 0x6E, [Key.Divide] = 0x6F,
            [Key.NumLock] = 0x90, [Key.Scroll] = 0x91,
            [Key.LeftShift] = 0xA0, [Key.RightShift] = 0xA1,
            [Key.LeftCtrl] = 0xA2, [Key.RightCtrl] = 0xA3,
            [Key.LeftAlt] = 0xA4, [Key.RightAlt] = 0xA5,
            [Key.BrowserBack] = 0xA6, [Key.BrowserForward] = 0xA7, [Key.BrowserRefresh] = 0xA8,
            [Key.BrowserStop] = 0xA9, [Key.BrowserSearch] = 0xAA, [Key.BrowserFavorites] = 0xAB,
            [Key.BrowserHome] = 0xAC, [Key.VolumeMute] = 0xAD, [Key.VolumeDown] = 0xAE,
            [Key.VolumeUp] = 0xAF, [Key.MediaNextTrack] = 0xB0, [Key.MediaPreviousTrack] = 0xB1,
            [Key.MediaStop] = 0xB2, [Key.MediaPlayPause] = 0xB3, [Key.LaunchMail] = 0xB4,
            [Key.SelectMedia] = 0xB5, [Key.LaunchApplication1] = 0xB6, [Key.LaunchApplication2] = 0xB7,
            [Key.OemSemicolon] = 0xBA, [Key.OemPlus] = 0xBB, [Key.OemComma] = 0xBC,
            [Key.OemMinus] = 0xBD, [Key.OemPeriod] = 0xBE, [Key.OemQuestion] = 0xBF,
            [Key.OemTilde] = 0xC0, [Key.AbntC1] = 0xC1, [Key.AbntC2] = 0xC2,
            [Key.OemOpenBrackets] = 0xDB, [Key.OemPipe] = 0xDC, [Key.OemCloseBrackets] = 0xDD,
            [Key.OemQuotes] = 0xDE, [Key.Oem8] = 0xDF, [Key.OemBackslash] = 0xE2,
            [Key.OemClear] = 0xFE,
        };

        private static readonly Dictionary<int, Key> VkToKey = BuildReverse();

        private static Dictionary<int, Key> BuildReverse()
        {
            for (int i = 0; i <= 9; i++) KeyToVk[Key.D0 + i] = 0x30 + i;
            for (int i = 0; i < 26; i++) KeyToVk[Key.A + i] = 0x41 + i;
            for (int i = 0; i <= 9; i++) KeyToVk[Key.NumPad0 + i] = 0x60 + i;
            for (int i = 0; i < 24; i++) KeyToVk[Key.F1 + i] = 0x70 + i;

            var rev = new Dictionary<int, Key>(KeyToVk.Count);
            foreach (var kv in KeyToVk)
            {
                rev.TryAdd(kv.Value, kv.Key);
            }
            return rev;
        }

        public static int VirtualKeyFromKey(Key key)
        {
            _ = VkToKey; // ensure static ranges populated
            return KeyToVk.TryGetValue(key, out int vk) ? vk : 0;
        }

        public static Key KeyFromVirtualKey(int virtualKey)
            => VkToKey.TryGetValue(virtualKey, out Key key) ? key : Key.None;
    }
}

namespace DS4WinWPF
{
    public static class App
    {
        public static DS4Windows.ControlService rootHub;
        public static readonly System.Net.Http.HttpClient requestClient = new();
        public static bool IsHeadlessSidecar => true;
    }
}

namespace DS4WinWPF.DS4Forms
{
    public static class MainWindow
    {
        public static List<System.Diagnostics.ProcessPriorityClass> ProcessPriorityClasses { get; } =
        [
            System.Diagnostics.ProcessPriorityClass.Normal,
            System.Diagnostics.ProcessPriorityClass.AboveNormal,
            System.Diagnostics.ProcessPriorityClass.High,
            System.Diagnostics.ProcessPriorityClass.RealTime
        ];
    }

    public enum ViiperSetupPromptDecision
    {
        Cancel,
        InstallStandard,
        InstallPortable,
        UseExisting,
        ContinueLimited
    }

    public sealed class ViiperSetupPrompt : System.Windows.Window
    {
        public ViiperSetupPromptDecision Decision { get; set; } = ViiperSetupPromptDecision.Cancel;
        public bool DontShowAgain { get; set; }
        public bool SuppressFuturePrompts { get; set; }
        public bool ExitApplicationRequested { get; set; }
        public string SelectedExistingPath { get; set; }

        public ViiperSetupPrompt(
            string statusText,
            string alternativeViiperPath,
            bool citrixConflict,
            bool verifiedUpdateRequired,
            bool usbipReplacementRequired,
            bool mandatoryRepairRequired = false,
            bool repairNeeded = false)
        {
            DS4Windows.AppLogger.LogToGui($"[Headless] VIIPER setup prompt suppressed: {statusText}", false);
        }

        public override bool? ShowDialog() => false;
    }

    public sealed class ViiperSetupProgress : IDisposable
    {
        public static Action<string> OnProgress { get; set; }
        private readonly string _logPath;

        public ViiperSetupProgress(string logPath) => _logPath = logPath;
        public void ShowPreparing() => OnProgress?.Invoke("Preparing VIIPER driver setup...");
        public void SetPhase(string stage) => OnProgress?.Invoke(stage ?? "");
        public void Report(string stage) => OnProgress?.Invoke(stage ?? "");
        public void UpdateStatus(string stage) => OnProgress?.Invoke(stage ?? "");
        public void Finish(bool succeeded) => OnProgress?.Invoke(succeeded ? "Setup completed." : "Setup failed.");
        public int WaitForProcess(System.Diagnostics.Process process)
        {
            if (process == null) return -1;
            process.WaitForExit();
            return process.ExitCode;
        }
        public void Close() { }
        public void Dispose() { }
    }

    public static class NexusDialog
    {
        public static System.Windows.MessageBoxResult Show(
            System.Windows.Window owner,
            string message,
            string title,
            System.Windows.MessageBoxButton buttons = System.Windows.MessageBoxButton.OK,
            System.Windows.MessageBoxImage icon = System.Windows.MessageBoxImage.Information)
        {
            return System.Windows.MessageBox.Show(owner, message, title, buttons, icon);
        }

        public static System.Windows.MessageBoxResult ConfirmDelete(
            System.Windows.Window owner,
            string message,
            string title,
            string confirmLabel = "Confirm")
        {
            DS4Windows.AppLogger.LogToGui($"[Headless] ConfirmDialog '{title}': {message}", false);
            return System.Windows.MessageBoxResult.No;
        }
    }

    public static class NexusMessageWindow
    {
        public static Action<string, string, string> OnNotice { get; set; }

        public static void Show(
            System.Windows.Window owner,
            string title,
            string message,
            string logPath = null)
        {
            DS4Windows.AppLogger.LogToGui($"[Headless] {title}: {message}", false);
            OnNotice?.Invoke(title ?? "", message ?? "", logPath ?? "");
        }
    }

    public static class PortableRepairProgress
    {
        public static Action<string> OnProgress { get; set; }

        public static T Run<T>(
            System.Windows.Window owner,
            string initialMessage,
            Func<CancellationToken, IProgress<string>, Task<T>> action)
        {
            OnProgress?.Invoke(initialMessage ?? "");
            var progress = new Progress<string>(msg => OnProgress?.Invoke(msg ?? ""));
            return action(CancellationToken.None, progress).GetAwaiter().GetResult();
        }

        public static T Run<T>(
            System.Windows.Window owner,
            string initialMessage,
            Func<CancellationToken, Task<T>> action)
        {
            OnProgress?.Invoke(initialMessage ?? "");
            return action(CancellationToken.None).GetAwaiter().GetResult();
        }
    }
}

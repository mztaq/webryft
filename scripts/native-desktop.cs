// Test-only Win32 launcher. Rune's occlusion policy intentionally keeps windows
// on a private desktop drawing, even when the runner's Default desktop is locked.
// This never switches the user's input desktop or modifies application behavior.
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class WebryftNativeDesktop {
    [StructLayout(LayoutKind.Sequential)]
    private struct Security {
        public int Length;
        public IntPtr Descriptor;
        [MarshalAs(UnmanagedType.Bool)] public bool Inherit;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct Startup {
        public int Size;
        public string Reserved, Desktop, Title;
        public int X, Y, Width, Height, XChars, YChars, Fill;
        public uint Flags;
        public short Show, ReservedSize;
        public IntPtr ReservedBytes, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessInfo {
        public IntPtr Process, Thread;
        public uint ProcessId, ThreadId;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct SidAttributes { public IntPtr Sid; public uint Attributes; }
    public sealed class Result {
        public int ExitCode;
        public bool TimedOut;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateFileW(string path, uint access, uint share, ref Security security, uint disposition, uint flags, IntPtr template);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcessAsUserW(IntPtr token, string executable, StringBuilder arguments, IntPtr processSecurity, IntPtr threadSecurity,
        bool inherit, uint flags, IntPtr environment, string directory, ref Startup startup, out ProcessInfo process);
    [DllImport("kernel32.dll")] private static extern IntPtr GetCurrentProcess();
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SaferCreateLevel(uint scope, uint level, uint flags, out IntPtr handle, IntPtr reserved);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SaferComputeTokenFromLevel(IntPtr level, IntPtr original, out IntPtr token, uint flags, IntPtr reserved);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SaferCloseLevel(IntPtr level);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern bool ConvertStringSidToSidW(string value, out IntPtr sid);
    [DllImport("advapi32.dll")] private static extern uint GetLengthSid(IntPtr sid);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SetTokenInformation(IntPtr token, int kind, IntPtr data, int length);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool GetTokenInformation(IntPtr token, int kind, out int data, int length, out int required);
    [DllImport("kernel32.dll")] private static extern IntPtr LocalFree(IntPtr memory);
    [DllImport("kernel32.dll", SetLastError = true)] private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);
    [DllImport("kernel32.dll", SetLastError = true)] private static extern bool GetExitCodeProcess(IntPtr process, out uint code);
    [DllImport("kernel32.dll", SetLastError = true)] private static extern bool TerminateProcess(IntPtr process, uint code);
    [DllImport("kernel32.dll")] private static extern bool CloseHandle(IntPtr handle);

    private static IntPtr File(string path, uint access, uint disposition) {
        var security = new Security { Length = Marshal.SizeOf(typeof(Security)), Inherit = true };
        var handle = CreateFileW(path, access, 3, ref security, disposition, 0x80, IntPtr.Zero);
        if (handle == new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot open native test log");
        return handle;
    }
    private static void Close(ref IntPtr handle) {
        if (handle != IntPtr.Zero) { CloseHandle(handle); handle = IntPtr.Zero; }
    }
    private static IntPtr StandardToken() {
        // Hosted Windows runners are elevated. WebView2 de-elevation needs an
        // Explorer broker on that same desktop (MicrosoftEdge/WebView2Feedback#2005).
        // Run the test as a normal medium-integrity process, retaining its user SID.
        IntPtr original = IntPtr.Zero, level = IntPtr.Zero, restricted = IntPtr.Zero, medium = IntPtr.Zero, label = IntPtr.Zero;
        try {
            // Assign primary, duplicate, query, adjust default and adjust session ID.
            // Restricted-token handles retain the access granted to the original.
            if (!OpenProcessToken(GetCurrentProcess(), 0x18B, out original)) throw new Win32Exception(Marshal.GetLastWin32Error());
            // Use Windows' normal-user policy to establish a LUA token, including
            // its elevation state; disabling an admin SID alone retains Full on CI.
            if (!SaferCreateLevel(1, 0x20000, 1, out level, IntPtr.Zero) ||
                !SaferComputeTokenFromLevel(level, original, out restricted, 0, IntPtr.Zero))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot create normal-user test token");
            if (!ConvertStringSidToSidW("S-1-16-8192", out medium)) throw new Win32Exception(Marshal.GetLastWin32Error());
            int header = Marshal.SizeOf(typeof(SidAttributes)), sidLength = (int)GetLengthSid(medium);
            label = Marshal.AllocHGlobal(header + sidLength);
            var bytes = new byte[sidLength];
            Marshal.Copy(medium, bytes, 0, sidLength);
            var sid = IntPtr.Add(label, header);
            Marshal.Copy(bytes, 0, sid, sidLength);
            Marshal.StructureToPtr(new SidAttributes { Sid = sid, Attributes = 0x20 }, label, false);
            if (!SetTokenInformation(restricted, 25, label, header + sidLength))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot set native test integrity (" + Marshal.GetLastWin32Error() + ")");
            int elevated, required;
            if (!GetTokenInformation(restricted, 20, out elevated, 4, out required)) throw new Win32Exception(Marshal.GetLastWin32Error());
            if (elevated != 0) throw new InvalidOperationException("Native test token is still elevated");
            Console.WriteLine("Native desktop replay: restricted medium-integrity process");
            var result = restricted; restricted = IntPtr.Zero;
            return result;
        } finally {
            Close(ref original); Close(ref restricted);
            if (level != IntPtr.Zero) SaferCloseLevel(level);
            if (medium != IntPtr.Zero) LocalFree(medium);
            if (label != IntPtr.Zero) Marshal.FreeHGlobal(label);
        }
    }
    public static Result Run(string executable, string arguments, string directory, string stdout, string stderr, uint timeout) {
        var name = "WebryftTest-" + Guid.NewGuid().ToString("N");
        var desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot create native test desktop");
        IntPtr input = IntPtr.Zero, output = IntPtr.Zero, error = IntPtr.Zero, token = IntPtr.Zero;
        var child = new ProcessInfo();
        bool exited = false;
        try {
            input = File("NUL", 0x80000000, 3);
            output = File(stdout, 0x40000000, 2);
            error = File(stderr, 0x40000000, 2);
            var startup = new Startup {
                Size = Marshal.SizeOf(typeof(Startup)), Desktop = name,
                Flags = 0x101, Show = 1, Input = input, Output = output, Error = error
            };
            var command = new StringBuilder("\"" + executable + "\" " + arguments);
            token = StandardToken();
            if (!CreateProcessAsUserW(token, executable, command, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, directory, ref startup, out child))
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot launch native test desktop process (" + Marshal.GetLastWin32Error() + ")");
            Close(ref child.Thread);
            Close(ref input); Close(ref output); Close(ref error);
            var wait = WaitForSingleObject(child.Process, timeout);
            bool timedOut = wait == 258;
            if (timedOut) {
                if (!TerminateProcess(child.Process, 1)) throw new Win32Exception(Marshal.GetLastWin32Error());
                wait = WaitForSingleObject(child.Process, 5000);
            }
            if (wait != 0) throw new Win32Exception(Marshal.GetLastWin32Error(), "Native test wait failed");
            exited = true;
            uint code;
            if (!GetExitCodeProcess(child.Process, out code)) throw new Win32Exception(Marshal.GetLastWin32Error());
            return new Result { ExitCode = unchecked((int)code), TimedOut = timedOut };
        } finally {
            if (!exited && child.Process != IntPtr.Zero) { TerminateProcess(child.Process, 1); WaitForSingleObject(child.Process, 5000); }
            Close(ref child.Thread); Close(ref child.Process);
            Close(ref token);
            Close(ref input); Close(ref output); Close(ref error);
            CloseDesktop(desktop);
        }
    }
}

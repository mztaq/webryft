// Test-only Win32 launcher. Rune's occlusion policy intentionally keeps windows
// on a private desktop drawing, even when the runner's Default desktop is locked.
// This never switches the user's input desktop or modifies application behavior.
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Security.AccessControl;
using System.Security.Principal;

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
    [StructLayout(LayoutKind.Sequential)] private struct UnicodeName { public ushort Length, Maximum; public IntPtr Buffer; }
    [StructLayout(LayoutKind.Sequential)] private struct ObjectAttributes {
        public int Length; public IntPtr Root, Name; public uint Attributes; public IntPtr Security, Quality;
    }
    public sealed class Result {
        public int ExitCode;
        public bool TimedOut;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", EntryPoint = "CreateDesktopW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateDesktopSec(string name, IntPtr device, IntPtr mode, uint flags, uint access, ref Security security);
    [DllImport("user32.dll")] private static extern IntPtr GetProcessWindowStation();
    [DllImport("user32.dll", SetLastError = true)] private static extern bool GetUserObjectSecurity(IntPtr handle, ref int kind, byte[] data, uint length, out uint required);
    [DllImport("user32.dll", SetLastError = true)] private static extern bool SetUserObjectSecurity(IntPtr handle, ref int kind, byte[] data);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateFileW(string path, uint access, uint share, ref Security security, uint disposition, uint flags, IntPtr template);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcessAsUserW(IntPtr token, string executable, StringBuilder arguments, IntPtr processSecurity, IntPtr threadSecurity,
        bool inherit, uint flags, IntPtr environment, string directory, ref Startup startup, out ProcessInfo process);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern bool LogonUserW(string user, string domain, string password, uint type, uint provider, out IntPtr token);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern bool CreateProcessWithLogonW(string user, string domain, string password, uint logonFlags,
        string executable, StringBuilder arguments, uint flags, IntPtr environment, string directory, ref Startup startup, out ProcessInfo process);
    [DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string text, uint revision, out IntPtr descriptor, out uint size);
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
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] private static extern IntPtr CreateMutexW(IntPtr security, bool owner, string name);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool GetKernelObjectSecurity(IntPtr handle, int kind, byte[] data, uint length, out uint required);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool SetKernelObjectSecurity(IntPtr handle, int kind, byte[] data);
    [DllImport("ntdll.dll")] private static extern int NtOpenDirectoryObject(out IntPtr directory, uint access, ref ObjectAttributes attributes);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool ImpersonateLoggedOnUser(IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)] private static extern bool RevertToSelf();

    private static IntPtr File(string path, uint access, uint disposition) {
        var security = new Security { Length = Marshal.SizeOf(typeof(Security)), Inherit = true };
        var handle = CreateFileW(path, access, 3, ref security, disposition, 0x80, IntPtr.Zero);
        if (handle == new IntPtr(-1)) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot open native test log");
        return handle;
    }
    private static void Close(ref IntPtr handle) {
        if (handle != IntPtr.Zero) { CloseHandle(handle); handle = IntPtr.Zero; }
    }
    public static byte[] GrantStation(string sid) {
        int kind = 4; uint required;
        var station = GetProcessWindowStation();
        GetUserObjectSecurity(station, ref kind, null, 0, out required);
        if (required == 0) throw new Win32Exception(Marshal.GetLastWin32Error());
        var original = new byte[required];
        if (!GetUserObjectSecurity(station, ref kind, original, required, out required)) throw new Win32Exception(Marshal.GetLastWin32Error());
        var descriptor = new RawSecurityDescriptor(original, 0);
        descriptor.DiscretionaryAcl.InsertAce(descriptor.DiscretionaryAcl.Count,
            new CommonAce(AceFlags.None, AceQualifier.AccessAllowed, 0xF037F, new SecurityIdentifier(sid), false, null));
        var bytes = new byte[descriptor.BinaryLength]; descriptor.GetBinaryForm(bytes, 0);
        if (!SetUserObjectSecurity(station, ref kind, bytes)) throw new Win32Exception(Marshal.GetLastWin32Error());
        return original;
    }
    public static void RestoreStation(byte[] original) {
        int kind = 4;
        if (!SetUserObjectSecurity(GetProcessWindowStation(), ref kind, original)) throw new Win32Exception(Marshal.GetLastWin32Error());
    }
    private static IntPtr SessionNamespace(uint access) {
        var path = "\\Sessions\\" + System.Diagnostics.Process.GetCurrentProcess().SessionId + "\\BaseNamedObjects";
        var text = Marshal.StringToHGlobalUni(path);
        var name = Marshal.AllocHGlobal(Marshal.SizeOf(typeof(UnicodeName)));
        try {
            Marshal.StructureToPtr(new UnicodeName { Length = (ushort)(path.Length * 2), Maximum = (ushort)((path.Length + 1) * 2), Buffer = text }, name, false);
            var attributes = new ObjectAttributes { Length = Marshal.SizeOf(typeof(ObjectAttributes)), Name = name, Attributes = 0x40 };
            IntPtr directory; int status = NtOpenDirectoryObject(out directory, access, ref attributes);
            if (status < 0) throw new InvalidOperationException("Cannot open test session object namespace (NTSTATUS " + status.ToString("X8") + ")");
            return directory;
        } finally { Marshal.FreeHGlobal(name); Marshal.FreeHGlobal(text); }
    }
    private static byte[] GrantObject(IntPtr handle, string sid, int mask, int information) {
        uint required; GetKernelObjectSecurity(handle, information, null, 0, out required);
        if (required == 0) throw new Win32Exception(Marshal.GetLastWin32Error());
        var original = new byte[required];
        if (!GetKernelObjectSecurity(handle, information, original, required, out required)) throw new Win32Exception(Marshal.GetLastWin32Error());
        var descriptor = new RawSecurityDescriptor(original, 0);
        descriptor.DiscretionaryAcl.InsertAce(descriptor.DiscretionaryAcl.Count,
            new CommonAce(AceFlags.None, AceQualifier.AccessAllowed, mask, new SecurityIdentifier(sid), false, null));
        var bytes = new byte[descriptor.BinaryLength]; descriptor.GetBinaryForm(bytes, 0);
        if (!SetKernelObjectSecurity(handle, 4, bytes)) throw new Win32Exception(Marshal.GetLastWin32Error());
        return original;
    }
    private static IntPtr GrantBrowserStartup(string sid, out byte[] original) {
        // Chromium shares this startup mutex across profiles in a session. The
        // runner's earlier browser tests create it with their logon SID's ACL.
        // Hold a handle, grant only the temporary account, then restore its DACL.
        // See MicrosoftEdge/WebView2Feedback#5811 (ERROR_BUSY / ProcessSingleton).
        var mutex = CreateMutexW(IntPtr.Zero, false, "Local\\ChromeProcessSingletonStartup!");
        if (mutex == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        original = null;
        try {
            original = GrantObject(mutex, sid, 0x1F0001, 20);
            IntPtr label; uint size;
            if (!ConvertStringSecurityDescriptorToSecurityDescriptorW("S:(ML;;NW;;;ME)", 1, out label, out size)) throw new Win32Exception(Marshal.GetLastWin32Error());
            try {
                var bytes = new byte[size]; Marshal.Copy(label, bytes, 0, (int)size);
                if (!SetKernelObjectSecurity(mutex, 16, bytes)) throw new Win32Exception(Marshal.GetLastWin32Error());
            } finally { LocalFree(label); }
            return mutex;
        } catch {
            try { if (original != null && !SetKernelObjectSecurity(mutex, 20, original)) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot restore failed startup grant"); }
            finally { CloseHandle(mutex); }
            throw;
        }
    }
    private static IntPtr UserEnvironment(string directory, string user) {
        var home = Path.Combine(directory, "experimental/rune/target/test-user-data", user);
        var vars = new SortedDictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (DictionaryEntry entry in Environment.GetEnvironmentVariables()) vars[(string)entry.Key] = (string)entry.Value;
        vars["USERPROFILE"] = home; vars["USERNAME"] = user; vars["USERDOMAIN"] = Environment.MachineName;
        vars["APPDATA"] = Path.Combine(home, "Roaming"); vars["LOCALAPPDATA"] = Path.Combine(home, "Local");
        vars["TEMP"] = vars["TMP"] = Path.Combine(home, "Temp");
        Directory.CreateDirectory(vars["APPDATA"]); Directory.CreateDirectory(vars["LOCALAPPDATA"]); Directory.CreateDirectory(vars["TEMP"]);
        var entries = new List<string>(); foreach (var entry in vars) entries.Add(entry.Key + "=" + entry.Value);
        return Marshal.StringToHGlobalUni(string.Join("\0", entries.ToArray()) + "\0\0");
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
        return RunAsUser(executable, arguments, directory, stdout, stderr, timeout, null, null, null);
    }
    public static Result RunAsUser(string executable, string arguments, string directory, string stdout, string stderr, uint timeout, string user, string password, string sid) {
        var name = "WebryftTest-" + Guid.NewGuid().ToString("N");
        IntPtr desktop;
        if (user == null) desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
        else {
            IntPtr descriptor; uint size;
            if (!ConvertStringSecurityDescriptorToSecurityDescriptorW("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;" + sid + ")", 1, out descriptor, out size)) throw new Win32Exception(Marshal.GetLastWin32Error());
            try {
                var security = new Security { Length = Marshal.SizeOf(typeof(Security)), Descriptor = descriptor };
                desktop = CreateDesktopSec(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, ref security);
            } finally { LocalFree(descriptor); }
        }
        if (desktop == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot create native test desktop");
        IntPtr input = IntPtr.Zero, output = IntPtr.Zero, error = IntPtr.Zero, token = IntPtr.Zero, environment = IntPtr.Zero, startupMutex = IntPtr.Zero, objectNamespace = IntPtr.Zero;
        byte[] startupSecurity = null, namespaceSecurity = null;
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
            bool launched;
            if (user == null) {
                token = StandardToken();
                launched = CreateProcessAsUserW(token, executable, command, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, directory, ref startup, out child);
            } else {
                if (!LogonUserW(user, Environment.MachineName, password, 2, 0, out token)) throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot log on native test account");
                int elevated, required;
                if (!GetTokenInformation(token, 20, out elevated, 4, out required)) throw new Win32Exception(Marshal.GetLastWin32Error());
                if (elevated != 0) throw new InvalidOperationException("Native test account is elevated");
                Console.WriteLine("Native desktop replay: verified standard test account");
                objectNamespace = SessionNamespace(0x60000);
                namespaceSecurity = GrantObject(objectNamespace, sid, 0x2000F, 4);
                startupMutex = GrantBrowserStartup(sid, out startupSecurity);
                if (!ImpersonateLoggedOnUser(token)) throw new Win32Exception(Marshal.GetLastWin32Error());
                try {
                    var probeDirectory = SessionNamespace(0xF); Close(ref probeDirectory);
                    var probeMutex = CreateMutexW(IntPtr.Zero, false, "Local\\ChromeProcessSingletonStartup!");
                    if (probeMutex == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error(), "Test account cannot open browser startup mutex");
                    Close(ref probeMutex);
                } finally { if (!RevertToSelf()) throw new Win32Exception(Marshal.GetLastWin32Error()); }
                Console.WriteLine("Native desktop replay: session namespace and startup mutex access verified");
                environment = UserEnvironment(directory, user);
                launched = CreateProcessWithLogonW(user, Environment.MachineName, password, 1, executable, command, 0x400, environment, directory, ref startup, out child);
            }
            if (!launched)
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
            if (environment != IntPtr.Zero) Marshal.FreeHGlobal(environment);
            Close(ref input); Close(ref output); Close(ref error);
            Exception cleanup = null;
            try {
                if (startupMutex != IntPtr.Zero && startupSecurity != null && !SetKernelObjectSecurity(startupMutex, 20, startupSecurity))
                    throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot restore browser startup mutex access");
            } catch (Exception e) { cleanup = e; }
            try {
                if (objectNamespace != IntPtr.Zero && namespaceSecurity != null && !SetKernelObjectSecurity(objectNamespace, 4, namespaceSecurity))
                    throw new Win32Exception(Marshal.GetLastWin32Error(), "Cannot restore session namespace access");
            } catch (Exception e) { if (cleanup == null) cleanup = e; }
            Close(ref startupMutex); Close(ref objectNamespace); CloseDesktop(desktop);
            if (cleanup != null) throw cleanup;
        }
    }
}

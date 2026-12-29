# Run a command at Medium integrity on Windows so WebView2 honors
# WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS (ignored by WebView2 150+ when elevated,
# as on GitHub Actions windows-latest).
param(
  [Parameter(Mandatory)]
  [string]$Command
)

$ErrorActionPreference = 'Stop'

$principal = [Security.Principal.WindowsPrincipal]::new(
  [Security.Principal.WindowsIdentity]::GetCurrent()
)
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  $LASTEXITCODE = 0
  Invoke-Expression $Command
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  if (-not $?) { exit 1 }
  exit 0
}

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class MediumIntegrityRunner {
  const uint SAFER_SCOPEID_USER = 2;
  const uint SAFER_LEVELID_NORMALUSER = 0x20000;
  const uint SAFER_LEVEL_OPEN = 1;
  const int TokenIntegrityLevel = 25;
  const uint SE_GROUP_INTEGRITY = 0x00000020;
  const int STARTF_USESTDHANDLES = 0x00000100;
  const uint INFINITE = 0xFFFFFFFF;

  [StructLayout(LayoutKind.Sequential)]
  struct SID_AND_ATTRIBUTES {
    public IntPtr Sid;
    public uint Attributes;
  }

  [StructLayout(LayoutKind.Sequential)]
  struct TOKEN_MANDATORY_LABEL {
    public SID_AND_ATTRIBUTES Label;
  }

  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb;
    public string lpReserved;
    public string lpDesktop;
    public string lpTitle;
    public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
    public short wShowWindow, cbReserved2;
    public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
  }

  [StructLayout(LayoutKind.Sequential)]
  struct PROCESS_INFORMATION {
    public IntPtr hProcess, hThread;
    public int dwProcessId, dwThreadId;
  }

  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool SaferCreateLevel(
    uint dwScopeId, uint dwLevelId, uint OpenFlags, out IntPtr pLevelHandle, IntPtr lpReserved);

  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool SaferComputeTokenFromLevel(
    IntPtr LevelHandle, IntPtr InAccessToken, out IntPtr OutAccessToken, uint dwFlags, IntPtr lpReserved);

  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool SaferCloseLevel(IntPtr hLevelHandle);

  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool ConvertStringSidToSid(string StringSid, out IntPtr Sid);

  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool SetTokenInformation(
    IntPtr TokenHandle, int TokenInformationClass, IntPtr TokenInformation, int TokenInformationLength);

  [DllImport("advapi32.dll", SetLastError = true)]
  static extern uint GetLengthSid(IntPtr pSid);

  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool CreateProcessAsUser(
    IntPtr hToken, string lpApplicationName, StringBuilder lpCommandLine,
    IntPtr lpProcessAttributes, IntPtr lpThreadAttributes, bool bInheritHandles,
    uint dwCreationFlags, IntPtr lpEnvironment, string lpCurrentDirectory,
    ref STARTUPINFO lpStartupInfo, out PROCESS_INFORMATION lpProcessInformation);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern uint WaitForSingleObject(IntPtr hHandle, uint dwMilliseconds);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern bool GetExitCodeProcess(IntPtr hProcess, out uint lpExitCode);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern bool CloseHandle(IntPtr hObject);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern IntPtr LocalFree(IntPtr hMem);

  [DllImport("kernel32.dll", SetLastError = true)]
  static extern IntPtr GetStdHandle(int nStdHandle);

  public static int Run(string commandLine, string workingDirectory) {
    IntPtr level = IntPtr.Zero, token = IntPtr.Zero, sid = IntPtr.Zero, buf = IntPtr.Zero;
    try {
      if (!SaferCreateLevel(SAFER_SCOPEID_USER, SAFER_LEVELID_NORMALUSER, SAFER_LEVEL_OPEN, out level, IntPtr.Zero))
        throw new Win32Exception(Marshal.GetLastWin32Error(), "SaferCreateLevel");
      if (!SaferComputeTokenFromLevel(level, IntPtr.Zero, out token, 0, IntPtr.Zero))
        throw new Win32Exception(Marshal.GetLastWin32Error(), "SaferComputeTokenFromLevel");
      if (!ConvertStringSidToSid("S-1-16-8192", out sid))
        throw new Win32Exception(Marshal.GetLastWin32Error(), "ConvertStringSidToSid");
      var tml = new TOKEN_MANDATORY_LABEL {
        Label = new SID_AND_ATTRIBUTES { Sid = sid, Attributes = SE_GROUP_INTEGRITY }
      };
      int len = Marshal.SizeOf<TOKEN_MANDATORY_LABEL>() + (int)GetLengthSid(sid);
      buf = Marshal.AllocHGlobal(len);
      Marshal.StructureToPtr(tml, buf, false);
      if (!SetTokenInformation(token, TokenIntegrityLevel, buf, len))
        throw new Win32Exception(Marshal.GetLastWin32Error(), "SetTokenInformation");

      var si = new STARTUPINFO {
        cb = Marshal.SizeOf<STARTUPINFO>(),
        dwFlags = STARTF_USESTDHANDLES,
        hStdInput = GetStdHandle(-10),
        hStdOutput = GetStdHandle(-11),
        hStdError = GetStdHandle(-12),
      };
      PROCESS_INFORMATION pi;
      var cmd = new StringBuilder(commandLine);
      if (!CreateProcessAsUser(token, null, cmd, IntPtr.Zero, IntPtr.Zero, true, 0, IntPtr.Zero, workingDirectory, ref si, out pi))
        throw new Win32Exception(Marshal.GetLastWin32Error(), "CreateProcessAsUser");
      try {
        WaitForSingleObject(pi.hProcess, INFINITE);
        GetExitCodeProcess(pi.hProcess, out uint exitCode);
        return unchecked((int)exitCode);
      } finally {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
      }
    } finally {
      if (buf != IntPtr.Zero) Marshal.FreeHGlobal(buf);
      if (sid != IntPtr.Zero) LocalFree(sid);
      if (token != IntPtr.Zero) CloseHandle(token);
      if (level != IntPtr.Zero) SaferCloseLevel(level);
    }
  }
}
'@

$childScript = @"
`$LASTEXITCODE = 0
$Command
if (`$LASTEXITCODE -ne 0) { exit `$LASTEXITCODE }
if (-not `$?) { exit 1 }
"@
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($childScript))
$pwsh = (Get-Command pwsh).Source
$exitCode = [MediumIntegrityRunner]::Run("`"$pwsh`" -NoProfile -EncodedCommand $encoded", (Get-Location).Path)
exit $exitCode

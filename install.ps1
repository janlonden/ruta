# Installs the latest release of Ruta from GitHub on Windows. It puts ruta.exe in
# %LOCALAPPDATA%\Programs\Ruta and the shortcut Ruta.lnk in the Start menu. It doesn't change
# PATH. It runs in Windows PowerShell 5.1 and in PowerShell 7.
#
#     irm https://github.com/janlonden/ruta/releases/latest/download/install.ps1 | iex
#
# Running it again installs the latest release over the installed one, also while Ruta runs.
# docs/adr/0006-a-windows-release-with-a-powershell-install-script.md has the reasons.
#
# The file holds only ASCII characters, because Invoke-RestMethod in PowerShell 5.1 reads a
# download with no charset as Latin-1.

# The whole script is one script block. A download that stops halfway through lacks the
# closing brace, so PowerShell can't parse it and runs nothing. The block also keeps its
# variables and functions out of the session that `iex` runs it in.
& {
    $ErrorActionPreference = 'Stop'
    # The progress bar of Invoke-RestMethod in PowerShell 5.1 makes a download many times slower.
    $ProgressPreference = 'SilentlyContinue'

    $releases = 'https://github.com/janlonden/ruta/releases/latest/download'
    $archive = 'ruta-windows-x86_64.zip'
    # The ID that Ruta gives its process and its notifications (src/window/notifications.rs).
    # Windows shows a notification with the name and icon of the Start menu shortcut that
    # carries the same ID.
    $appUserModelId = 'io.github.janlonden.ruta'

    function Say($message) {
        Write-Host "ruta: $message"
    }

    # The architecture of Windows, not of the PowerShell process. A 32-bit PowerShell on 64-bit
    # Windows reports x86 in PROCESSOR_ARCHITECTURE and the machine in PROCESSOR_ARCHITEW6432 as
    # AMD64 or ARM64. The script doesn't read RuntimeInformation.OSArchitecture. In Windows
    # PowerShell 5.1 the type's name can find a copy of the type in PSReadLine, and on Jan's
    # Windows the property read as nothing, so the script refused that machine.
    function Get-Machine {
        if ($env:PROCESSOR_ARCHITEW6432) {
            return $env:PROCESSOR_ARCHITEW6432
        }
        $env:PROCESSOR_ARCHITECTURE
    }

    # Windows on Arm runs the x86_64 build through emulation, so it gets that build too. An x64
    # PowerShell that Windows on Arm emulates reports AMD64, which leads to the same build.
    function Test-Machine {
        $machine = Get-Machine
        if ($machine -notin 'AMD64', 'ARM64') {
            throw "releases exist only for x86_64 Windows, which Windows on Arm runs through emulation, and this machine is $machine. https://github.com/janlonden/ruta/blob/main/docs/install.md says how to build Ruta from source."
        }
    }

    # The checksum comes from the same release as the archive, so it catches a broken download
    # and not a changed release.
    function Get-Release($folder) {
        Say "downloading $archive"
        # PowerShell 5.1 may not offer TLS 1.2, which GitHub requires, unless it is asked to.
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        $zip = Join-Path $folder $archive
        Invoke-RestMethod -Uri "$releases/$archive" -OutFile $zip
        Invoke-RestMethod -Uri "$releases/$archive.sha256" -OutFile "$zip.sha256"
        $expected = ((Get-Content -LiteralPath "$zip.sha256" -Raw).Trim() -split '\s+')[0]
        $actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
        # -eq compares strings without case, and Get-FileHash writes the hash in capitals.
        if (-not $expected -or $expected -ne $actual) {
            throw "the checksum of $archive doesn't match. Nothing was installed."
        }
        Expand-Archive -LiteralPath $zip -DestinationPath $folder -Force
        Join-Path $folder 'ruta.exe'
    }

    # Writing to a temporary name and renaming it means an interrupted copy never leaves half
    # a ruta.exe. Windows allows renaming a running program but not writing over it or deleting
    # it, so the installed ruta.exe moves aside first, and the next launch of Ruta deletes it
    # (docs/design.md, Updates). The script first deletes every ruta.exe.old and
    # ruta.exe.old-<n> that it can. One that a Ruta still runs from, such as a shell host that
    # kept its terminals over an earlier update, can't be deleted, so ruta.exe moves to the
    # first ruta.exe.old-<n> that doesn't exist. Then no Ruta runs from ruta.exe, unless two
    # run at once, so the new file can take its place.
    function Install-Exe($downloaded, $programs) {
        New-Item -ItemType Directory -Path $programs -Force | Out-Null
        $exe = Join-Path $programs 'ruta.exe'
        $new = Join-Path $programs 'ruta.exe.new'
        Copy-Item -LiteralPath $downloaded -Destination $new -Force
        Get-ChildItem -LiteralPath $programs -File |
            Where-Object { $_.Name -match '^ruta\.exe\.old(-\d+)?$' } |
            ForEach-Object { Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }
        $old = Join-Path $programs 'ruta.exe.old'
        $number = 0
        while (Test-Path -LiteralPath $old) {
            $number += 1
            $old = Join-Path $programs "ruta.exe.old-$number"
        }
        try {
            if (Test-Path -LiteralPath $exe) {
                Move-Item -LiteralPath $exe -Destination $old
            }
            Move-Item -LiteralPath $new -Destination $exe -Force
        } catch {
            Remove-Item -LiteralPath $new -Force -ErrorAction SilentlyContinue
            # A ruta.exe that moved aside goes back, so a failed update leaves Ruta installed.
            if (-not (Test-Path -LiteralPath $exe)) {
                Move-Item -LiteralPath $old -Destination $exe -ErrorAction SilentlyContinue
            }
            throw "couldn't replace $exe. Quit every Ruta and run the command again."
        }
        $exe
    }

    # The shortcut's AppUserModelID is a property that neither WScript.Shell nor a cmdlet can
    # set, so a C# class sets it through IShellLinkW and IPropertyStore. The class is C# 5,
    # because Add-Type in PowerShell 5.1 compiles with the C# compiler of .NET Framework.
    function New-Shortcut($exe) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Text;

namespace RutaInstall
{
    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellLinkW
    {
        void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder file, int size, IntPtr data, uint flags);
        void GetIDList(out IntPtr list);
        void SetIDList(IntPtr list);
        void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder name, int size);
        void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string name);
        void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder folder, int size);
        void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string folder);
        void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder arguments, int size);
        void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string arguments);
        void GetHotkey(out short key);
        void SetHotkey(short key);
        void GetShowCmd(out int show);
        void SetShowCmd(int show);
        void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder file, int size, out int index);
        void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string file, int index);
        void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string path, uint reserved);
        void Resolve(IntPtr window, uint flags);
        void SetPath([MarshalAs(UnmanagedType.LPWStr)] string file);
    }

    // Add-Type treats a compiler warning as an error. The structs are public, so that no
    // compiler warns about the fields that the code never sets.
    [StructLayout(LayoutKind.Sequential)]
    public struct PropertyKey
    {
        public Guid FormatId;
        public uint PropertyId;
    }

    // A PROPVARIANT that holds a string: the type, three reserved words and the pointer.
    // The last field pads the struct to the size of a PROPVARIANT.
    [StructLayout(LayoutKind.Sequential)]
    public struct PropVariant
    {
        public ushort Type;
        public ushort Reserved1;
        public ushort Reserved2;
        public ushort Reserved3;
        public IntPtr Value;
        public IntPtr Padding;
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    public static class Shortcut
    {
        const ushort VT_LPWSTR = 31;

        public static void Create(string path, string target, string appUserModelId)
        {
            Type type = Type.GetTypeFromCLSID(new Guid("00021401-0000-0000-C000-000000000046"));
            object link = Activator.CreateInstance(type);
            try
            {
                ((IShellLinkW)link).SetPath(target);
                // PKEY_AppUserModel_ID
                PropertyKey key = new PropertyKey();
                key.FormatId = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3");
                key.PropertyId = 5;
                PropVariant value = new PropVariant();
                value.Type = VT_LPWSTR;
                value.Value = Marshal.StringToCoTaskMemUni(appUserModelId);
                try
                {
                    IPropertyStore store = (IPropertyStore)link;
                    store.SetValue(ref key, ref value);
                    store.Commit();
                }
                finally
                {
                    Marshal.FreeCoTaskMem(value.Value);
                }
                ((IPersistFile)link).Save(path, true);
            }
            finally
            {
                Marshal.ReleaseComObject(link);
            }
        }
    }
}
'@
        $lnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Ruta.lnk'
        [RutaInstall.Shortcut]::Create($lnk, $exe, $appUserModelId)
        $lnk
    }

    $folder = Join-Path ([IO.Path]::GetTempPath()) ('ruta-' + [Guid]::NewGuid())
    try {
        Test-Machine
        New-Item -ItemType Directory -Path $folder | Out-Null
        $downloaded = Get-Release $folder
        $exe = Install-Exe $downloaded (Join-Path $env:LOCALAPPDATA 'Programs\Ruta')
        $lnk = New-Shortcut $exe
        Say "installed $exe and $lnk"
        Say 'start Ruta from the Start menu'
    } catch {
        # `exit` would close the window that `iex` runs in, so the script only says what failed.
        Write-Host "ruta: $($_.Exception.Message)" -ForegroundColor Red
    } finally {
        Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
    }
}

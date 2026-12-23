# Embedded in LauncheR. Standard input contains the verified release archive.
$ErrorActionPreference = 'Stop'
$target = $env:LAUNCHER_TARGET
$parent = [Diagnostics.Process]::GetProcessById([int]$env:LAUNCHER_PARENT)
$expected = $env:LAUNCHER_VERSION
$folder = [IO.Path]::GetDirectoryName($target)
$temp = [IO.Path]::Combine($folder, [IO.Path]::GetRandomFileName() + '.exe')
$backup = $temp + '.bak'
$created = $false
$replaced = $false
function Start-Launcher {
    $info = [Diagnostics.ProcessStartInfo]::new($target)
    $info.WorkingDirectory = $folder
    $info.UseShellExecute = $false
    return [Diagnostics.Process]::Start($info)
}
try {
    Add-Type -AssemblyName System.IO.Compression
    $buffer = [IO.MemoryStream]::new()
    [Console]::OpenStandardInput().CopyTo($buffer)
    $buffer.Position = 0
    $zip = [IO.Compression.ZipArchive]::new($buffer, [IO.Compression.ZipArchiveMode]::Read)
    try {
        $entry = $zip.GetEntry('LauncheR.exe')
        if (!$entry -or $entry.Length -lt 1 -or $entry.Length -gt 128MB) { throw 'Invalid executable size' }
        $out = [IO.File]::Open($temp, 'CreateNew', 'Write', 'None')
        $created = $true
        try {
            $inputFile = $entry.Open()
            $chunk = [byte[]]::new(65536)
            while (($count = $inputFile.Read($chunk, 0, $chunk.Length)) -gt 0) {
                if ($out.Length + $count -gt $entry.Length) { throw 'Invalid archive' }
                $out.Write($chunk, 0, $count)
            }
            if ($out.Length -ne $entry.Length) { throw 'Incomplete archive' }
        } finally { $out.Dispose() }
    } finally { $zip.Dispose() }
    $version = [Diagnostics.FileVersionInfo]::GetVersionInfo($temp)
    if ($version.ProductName -cne 'LauncheR' -or $version.FileVersion -cne $expected) {
        throw 'Unexpected release identity'
    }
    [Console]::Out.WriteLine('READY')
    [Console]::Out.Flush()
    if (!$parent.WaitForExit(30000)) { throw 'Launcher still running' }
    try {
        [IO.File]::Replace($temp, $target, $backup)
        $replaced = $true
        $app = Start-Launcher
        if ($app.WaitForExit(1800)) { throw 'Startup failed' }
    } catch {
        if ($replaced) { [IO.File]::Replace($backup, $target, $temp) }
        elseif (![IO.File]::Exists($target) -and [IO.File]::Exists($backup)) {
            [IO.File]::Move($backup, $target)
        }
        $null = Start-Launcher
        Add-Type -AssemblyName System.Windows.Forms
        [void][Windows.Forms.MessageBox]::Show('Update failed. The previous version was restarted.', 'LauncheR')
        exit 1
    }
    [IO.File]::Delete($backup)
} finally {
    if ($created -and [IO.File]::Exists($temp)) { [IO.File]::Delete($temp) }
}

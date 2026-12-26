# Checks ScoutVision on a Windows PC: starts it with its own data, plays a film without sound, and looks at the window.
#   powershell -ExecutionPolicy Bypass -File windows\check.ps1 -App <folder with ScoutVision.exe> -Film <film> [-Out <folder>]
# Prints one line per check and leaves pictures of the screen and the log in Out.
param([Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Film, [string]$Out = "$env:TEMP\scoutvision-check")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type 'using System; using System.Runtime.InteropServices;
public struct Box { public int L, T, R, B; }
public class Win {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Box b);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}'
[void][Win]::SetProcessDPIAware()
$App = (Resolve-Path -LiteralPath $App).Path; $Film = (Resolve-Path -LiteralPath $Film).Path
New-Item -ItemType Directory -Force $Out | Out-Null; $Out = (Resolve-Path $Out).Path
$data = Join-Path $Out ("data-" + (Get-Date -Format HHmmss)); New-Item -ItemType Directory "$data\shelf" -Force | Out-Null
$script:failed = 0
function Check($passed, $what, $detail = '') { if ($passed) { "ok      $what  $detail" } else { $script:failed++; "FAILED  $what  $detail" } }

$start = New-Object Diagnostics.ProcessStartInfo "$App\ScoutVision.exe"
$start.UseShellExecute = $false; $start.RedirectStandardInput = $true; $start.RedirectStandardOutput = $true; $start.RedirectStandardError = $true
$start.StandardOutputEncoding = [Text.Encoding]::UTF8; $start.StandardErrorEncoding = [Text.Encoding]::UTF8
foreach ($pair in @{ SV_LOG = '1'; SV_MUTE = '1'; SV_DATA = $data; SV_LIBRARY = "$data\shelf" }.GetEnumerator()) { $start.EnvironmentVariables[$pair.Key] = $pair.Value }
$process = New-Object Diagnostics.Process; $process.StartInfo = $start
$log = [Collections.ArrayList]::Synchronized((New-Object Collections.ArrayList))
$errors = [Collections.ArrayList]::Synchronized((New-Object Collections.ArrayList))
$a = Register-ObjectEvent $process OutputDataReceived -MessageData $log -Action { if ($EventArgs.Data) { [void]$Event.MessageData.Add($EventArgs.Data) } }
$b = Register-ObjectEvent $process ErrorDataReceived -MessageData $errors -Action { if ($EventArgs.Data) { [void]$Event.MessageData.Add($EventArgs.Data) } }
[void]$process.Start(); $process.BeginOutputReadLine(); $process.BeginErrorReadLine()

function Send($command, $values) { $process.StandardInput.WriteLine((ConvertTo-Json @{ command = $command; args = $values } -Compress -Depth 8)); $process.StandardInput.Flush() }
function Player($command) { Send 'player' @{ command = $command } }
function Wait-For($pattern, $seconds, $from = 0) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    $line = @($log.ToArray()) | Select-Object -Skip $from | Where-Object { $_ -match $pattern } | Select-Object -Last 1
    if ($line) { return $line }
    if ($process.HasExited) { return $null }
    Start-Sleep -Milliseconds 100
  }
}
# The window as it stands on the screen, and how much of its middle is not black.
function Shot($name) {
  $process.Refresh(); $box = New-Object Box; [void][Win]::GetWindowRect($process.MainWindowHandle, [ref]$box)
  $w = $box.R - $box.L; $h = $box.B - $box.T
  $image = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($image)
  $g.CopyFromScreen($box.L, $box.T, 0, 0, $image.Size); $image.Save("$Out\$name.png"); $g.Dispose()
  $lit = 0; $count = 0
  for ($x = 0.2; $x -lt 0.8; $x += 0.02) { for ($y = 0.3; $y -lt 0.7; $y += 0.02) {
    $c = $image.GetPixel([int]($w * $x), [int]($h * $y)); $count++; if ($c.R + $c.G + $c.B -gt 24) { $lit++ } } }
  $image.Dispose(); [math]::Round(100 * $lit / $count)
}

try {
  Check (Wait-For '"command":"snapshot"' 30) 'the page is there and talks to the app'
  Start-Sleep 2; [void](Shot '1 home')
  Send 'open_film' @{ path = $Film }
  Check (Wait-For '"type":"firstFrame"' 30) 'a film opens'
  $picture = Wait-For '"type":"picture"' 10; Check $picture 'the picture is described' $picture
  $sound = Wait-For '"type":"sound"' 10; Check $sound 'the sound is described' $sound
  Player @{ type = 'seek'; position = 20; exact = $true }; Start-Sleep 2
  $lit = Shot '2 playing'; Check ($lit -gt 20) 'the film can be seen through the page' "$lit % of the middle is lit"
  $from = $log.Count; Start-Sleep 3
  $count = @($log.ToArray() | Select-Object -Skip $from | Where-Object { $_ -match '"type":"position"' }).Count
  Check ($count -ge 10 -and $count -le 14) 'the clock runs' "$count positions in 3 s"
  # Another size: the film has to follow.
  [void][Win]::SetWindowPos($process.MainWindowHandle, [IntPtr]::Zero, 60, 60, 1000, 620, 0x14); Start-Sleep 1
  $lit = Shot '3 smaller'; Check ($lit -gt 20) 'it follows the size of the window' "$lit %"
  $from = $log.Count; Player @{ type = 'pause' }; Check (Wait-For '"state":"paused"' 5 $from) 'it pauses'
  Start-Sleep 1; [void](Shot '4 paused')
  $from = $log.Count; Player @{ type = 'stop' }; Check (Wait-For '"state":"idle"' 5 $from) 'it stops'
  Check (Wait-For '"still":' 10 $from) 'a still is made for the recent films'
  Start-Sleep 2; [void](Shot '5 home again')
  Send 'close' @{}
  Check ($process.WaitForExit(8000)) 'it closes at once'
} finally {
  if (-not $process.HasExited) { $process.Kill() }
  $log.ToArray() | Set-Content -Encoding UTF8 "$Out\log.txt"; $errors.ToArray() | Set-Content -Encoding UTF8 "$Out\errors.txt"
  $a, $b | ForEach-Object { Unregister-Event -SourceIdentifier $_.Name }
}
"$script:failed failed. Pictures and log: $Out"
exit [int]($script:failed -gt 0)

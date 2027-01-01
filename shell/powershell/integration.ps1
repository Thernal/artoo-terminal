# Artoo's terminal marks for PowerShell (Windows PowerShell 5.1 and PowerShell 7): OSC 133 at each prompt (A), where the
# command line begins (B), its output (C) and its end with the exit code (D); OSC 633;E the command line; OSC 7 the
# folder. Loaded after your profile, only in Artoo's terminal: your own prompt is kept and drawn between the marks.
if ($global:__ArtooPrompt) { return }
$global:__ArtooPrompt = $function:prompt
$global:__ArtooRunning = $false

# A command line as an OSC may carry it: every byte but plain ASCII as \xHH, so the console's code page changes none.
function global:__ArtooEscape([string]$line) {
  $out = New-Object System.Text.StringBuilder
  foreach ($b in [System.Text.Encoding]::UTF8.GetBytes($line)) {
    if ($b -eq 0x5c) { [void]$out.Append('\\') }
    elseif ($b -lt 0x20 -or $b -eq 0x3b -or $b -gt 0x7e) { [void]$out.Append('\x' + $b.ToString('x2')) }
    else { [void]$out.Append([char]$b) }
  }
  $out.ToString()
}

function global:prompt {
  $ok = $global:?
  $code = $global:LASTEXITCODE
  $esc = [string][char]27
  $bel = [string][char]7
  $marks = ''
  if ($global:__ArtooRunning) {
    $ended = if ($ok) { 0 } elseif ($code) { $code } else { 1 }
    $marks += "$esc]133;D;$ended$bel"
    $global:__ArtooRunning = $false
  }
  $here = $ExecutionContext.SessionState.Path.CurrentLocation
  if ($here.Provider.Name -eq 'FileSystem') {
    $parts = $here.ProviderPath.Replace('\', '/').Split('/') | ForEach-Object { [Uri]::EscapeDataString($_) }
    $marks += "$esc]7;file://localhost/$($parts -join '/')$bel"
  }
  $marks += "$esc]133;A$bel"
  # Your prompt reads how the last command ended, as without Artoo.
  $global:LASTEXITCODE = $code
  if (-not $ok) { Write-Error 'failed' -ErrorAction Ignore }
  $own = & $global:__ArtooPrompt
  $marks + ($own -join '') + "$esc]133;B$bel"
}

# What is typed is read by PSReadLine: the command is known, and starts, once it gives the line.
if ($function:PSConsoleHostReadLine) {
  $global:__ArtooReadLine = $function:PSConsoleHostReadLine
  function global:PSConsoleHostReadLine {
    $line = & $global:__ArtooReadLine
    if ("$line".Trim()) {
      $esc = [string][char]27
      $bel = [string][char]7
      $global:__ArtooRunning = $true
      [Console]::Write("$esc]633;E;$(__ArtooEscape "$line")$bel$esc]133;C$bel")
    }
    $line
  }
}

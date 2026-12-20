# On a fresh GitHub VM, drive only the shipped Cockpit window with Windows
# accessibility patterns. Test only synthetic records, never record any URL, command line or UI text.
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:GITHUB_REPOSITORY -cne 'xydadada/cockpit-tools' -or $env:GITHUB_REF -cne 'refs/heads/codex/preview-flow-3be947fe') { throw 'Only on the fork disposable machine' }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PreviewKeyboard {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  public static bool ClickOffline(IntPtr owner, uint pid, int x, int y) {
    uint actual;
    if(GetForegroundWindow()!=owner || GetWindowThreadProcessId(owner,out actual)==0 || actual!=pid || !SetCursorPos(x,y))return false;
    if(GetForegroundWindow()!=owner)return false;
    mouse_event(2,0,0,0,UIntPtr.Zero);
    mouse_event(4,0,0,0,UIntPtr.Zero);
    return true;
  }
  [DllImport("user32.dll")] static extern IntPtr GetMenu(IntPtr window);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr menu);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetMenuStringW(IntPtr menu, uint index, System.Text.StringBuilder text, int size, uint flags);
  [StructLayout(LayoutKind.Sequential)] struct Rect {public int left,top,right,bottom;}
  [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr window, IntPtr menu, uint index, out Rect rect);
  public static bool MenuAction(IntPtr owner,uint pid,bool verify) {
    var menu=GetMenu(owner);
    if (GetForegroundWindow()!=owner || menu==IntPtr.Zero || GetMenuItemCount(menu)!=4) return false;
    var text=new System.Text.StringBuilder(160);
    uint index=verify ? 3u : 1u;
    if(GetMenuStringW(menu,index,text,160,0x400)==0)return false;
    var caption=text.ToString().Replace("&","").Trim();
    if(verify)return caption.StartsWith("已复制，按 Ctrl+V") || caption.StartsWith("Copied, press Ctrl+V");
    if(caption!="复制密码" && caption!="Copy password") return false;
    Rect rect;
    return GetMenuItemRect(owner,menu,index,out rect) && rect.right>rect.left && rect.bottom>rect.top &&
      ClickOffline(owner,pid,(rect.left+rect.right)/2,(rect.top+rect.bottom)/2);
  }
  public static uint ForegroundProcess() {
    uint id;
    GetWindowThreadProcessId(GetForegroundWindow(), out id);
    return id;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct GuiInfo {
    public int size, flags;
    public IntPtr active, focus, capture, menu, move, caret;
    public int left, top, right, bottom;
  }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr handle);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr handle, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr handle, uint flag);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr key, IntPtr data);
  public static bool Press(IntPtr owner, uint pid, int key) {
    uint actual;
    uint thread = GetWindowThreadProcessId(owner, out actual);
    if (thread == 0 || actual != pid || (key != 40 && key != 13)) return false;
    var info = new GuiInfo { size = Marshal.SizeOf<GuiInfo>() };
    if (!GetGUIThreadInfo(thread, ref info) || info.focus == IntPtr.Zero ||
        GetAncestor(info.focus, 2) != owner) return false;
    // Only Down and Enter, only to the focused child of our copy of Cockpit.
    int data = (key == 40 ? 0x01500001 : 0x001c0001);
    return PostMessageW(info.focus, 0x100, (IntPtr)key, (IntPtr)data) &&
           PostMessageW(info.focus, 0x101, (IntPtr)key, (IntPtr)(data | unchecked((int)0xc0000000)));
  }
}
'@
$package=Join-Path $env:RUNNER_TEMP 'isolated-preview'
$exe=Join-Path $package 'cockpit-tools.exe'
$meta=Get-Content -Raw -LiteralPath (Join-Path $package 'preview.json') | ConvertFrom-Json
$hash=(Get-FileHash -LiteralPath $exe).Hash
if ($meta.source -cne '3be947fe2886ecea0bb5a4aeefbb08bb115b5c78' -or $meta.identifier -cne 'com.jlcodes.cockpit-tools.local-preview' -or $meta.buildRevision -cne $env:GITHUB_SHA -or
    !$meta.testOnly -or !$meta.unsigned -or $env:PREVIEW_SHA256 -notmatch '^[0-9a-f]{64}$' -or $hash -ine $env:PREVIEW_SHA256) { throw 'Bad preview' }
if ($meta.files.PSObject.Properties.Name.Count -ne 35) { throw 'Incomplete package' }
foreach($entry in $meta.files.PSObject.Properties) {
  if((Get-FileHash -LiteralPath (Join-Path $package $entry.Name)).Hash -ine $entry.Value) {throw 'Bad package file'}
}
"Verified preview $($meta.source) $hash"
$isolated=Join-Path $env:RUNNER_TEMP ('ui-'+[guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $isolated
$route=$env:PREVIEW_ROUTE
if($route -notin 'recent','direct','setup','search','editor'){throw 'Unexpected route'}
$mode=$env:PREVIEW_WINDOW
if($mode -notin 'cockpit','edge','edge-private'){throw 'Unexpected test'}
$edge=Join-Path ${env:ProgramFiles(x86)} 'Microsoft\Edge\Application\msedge.exe'
$runtime=@(Get-ChildItem -Path (Join-Path ${env:ProgramFiles(x86)} 'Microsoft\EdgeWebView\Application\*\msedgewebview2.exe') -File)
if(!$runtime.Count -or !(Test-Path -LiteralPath $edge)) {throw 'Required Microsoft runtimes not installed'}
if(@(Get-NetFirewallProfile | Where-Object { !$_.Enabled }).Count){throw 'Expected active firewall profiles'}
foreach($program in @($exe,$edge)+$runtime.FullName){
  $id='PreviewOffline-'+[guid]::NewGuid().ToString('N')
  $null=New-NetFirewallRule -Name $id -DisplayName $id -Direction Outbound -Action Block -Program $program -Profile Any -Enabled True
  $rule=Get-NetFirewallRule -PolicyStore ActiveStore -Name $id
  if($rule.Action -ne 'Block' -or $rule.Enabled -ne 'True' -or $rule.Direction -ne 'Outbound'){throw 'Outbound rule not active'}
}
Write-Host "Offline rules active for desktop, Edge and WebView2. Mode $mode. Route $route."
$env:LOCALAPPDATA=$isolated
$data=Join-Path $isolated 'Cockpit Tools Preview\Data'
$details=Join-Path $data 'codex_accounts'
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--disable-background-networking --no-proxy-server --host-resolver-rules="MAP * ~NOTFOUND,EXCLUDE tauri.localhost,EXCLUDE localhost,EXCLUDE 127.0.0.1"'
$one='amber-ui@example.invalid----offline-first-qa----JBSWY3DPEHPK3PXP'
$two='birch-ui@example.invalid----offline-second-qa----GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ'
$group='Preview test group'
$step='launch'
$checks=0
function Confirm-Checkpoint([string]$label){
  $script:checks++
  Write-Host "PASS $script:checks $label"
}
function Get-Controls {
  $script:window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
}
function Find-PreviewElement([string]$pattern,[string]$kind='', [int]$tries=28) {
  for($attempt=0;$attempt -lt $tries;$attempt++){
    foreach($item in (Get-Controls)){
      try {
        $info=$item.Current
        if((!$kind -or $info.ControlType.ProgrammaticName -match $kind) -and $info.Name -match $pattern){return $item}
      } catch [Windows.Automation.ElementNotAvailableException] {}
    }
    Start-Sleep -Milliseconds 260
  }
  if($tries -gt 1){throw 'No matching control'}
}
function Invoke-PreviewElement([object]$item){
  if(!$item.Current.IsEnabled) {throw 'Control disabled'}
  $action=$null
  if ($item.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern,[ref]$action)) {$action.Invoke()}
  elseif ($item.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$action)) {
    if($action.Current.ExpandCollapseState -eq 'Expanded'){$action.Collapse()}else{$action.Expand()}
  }
  elseif ($item.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern,[ref]$action)) {$action.Select()}
  elseif ($item.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern,[ref]$action)) {$action.Toggle()}
  else {throw 'Unsupported control'}
  Start-Sleep -Milliseconds 450
}
function Set-PreviewInput([object]$item,[string]$text) {
  if(!$item.Current.HasKeyboardFocus){$item.SetFocus()}
  $pattern=$item.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
  $pattern.SetValue($text)
  Start-Sleep -Milliseconds 560
}
function Move-PreviewChoice([string]$label, [int]$steps) {
  $field=Find-PreviewElement $label 'ComboBox'
  if(!$field.Current.IsEnabled){throw 'List is disabled'}
  $field.SetFocus()
  Start-Sleep -Milliseconds 250
  for($k=0;$k -lt $steps;$k++){
    if(!$field.Current.HasKeyboardFocus -or ![PreviewKeyboard]::Press($proc.MainWindowHandle,$proc.Id,40)){throw 'Down not delivered'}
    Start-Sleep -Milliseconds 300
  }
}
function Get-LaunchButton([string]$caption) {
  $buttons=@(Get-Controls | Where-Object { $_.Current.ControlType -eq [Windows.Automation.ControlType]::Button -and $_.Current.Name -match $caption })
  if(!$buttons.Count){throw 'No matching launch button'}
  return $buttons[-1]
}
function Confirm-AccountChoice {
  $null=Find-PreviewElement '^(Change account|更换账号)$' 'Button' 50
  $all=@(Get-Controls)
  $labels=@($all | ForEach-Object { $_.Current.Name } | Where-Object { $_ })
  $at=[Array]::FindIndex([string[]]$labels,[Predicate[string]]{param($s) $s -match '^(Account for this sign-in|本次登录账号)$'})
  if($at -lt 0 -or $labels[$at+1] -notmatch '^(birch-ui@example\.invalid|bi\*{3}i@e\*{3}e\.invalid)( · #\d+)?$' -or
     $labels[$at+2] -notmatch '^(Change account|更换账号)$'){throw 'Unexpected account in OAuth dialog'}
  Confirm-Checkpoint 'the OAuth dialog shows the intended account beside Change account'
}
function Get-LoginOptions([int]$expected) {
  for($n=0;$n -lt 12;$n++){
    $list=Find-PreviewElement '选择一个账号登录|Choose an account to sign in' 'ControlType.List$' 1
    if(!$list -and $n -in 1,4,8){
      $field=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'ComboBox'
      $query=$field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
      $wanted=if($expected -eq 2){$group}else{'birch-ui'}
      if($query -cne $wanted){throw 'Search query was lost'}
      Write-Host 'Diagnostic: query retained, restoring focus to the picker'
      $field.SetFocus()
      $value=$field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
      $value.SetValue($wanted+' ')
      $value.SetValue($wanted)
      Start-Sleep -Milliseconds 120
      continue
    }
    if($list) {
      $options=@($list.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | Where-Object {
        $_.Current.ControlType -eq [Windows.Automation.ControlType]::ListItem -and $_.Current.Name.Contains($group)
      })
      if($options.Count -eq $expected) {return $options}
    }
    Start-Sleep -Milliseconds 250
  }
  throw 'Unexpected number of account choices'
}
function Select-PreviewOption([object]$option){
  # WebView2 may remove an option when UIA moves focus out of the picker.
  # Use its normal keyboard interaction, targeted at this VM process only.
  $hwnd=$proc.MainWindowHandle
  $owner=$script:window.Current
  if($owner.ProcessId -ne $proc.Id -or $owner.NativeWindowHandle -ne $hwnd.ToInt64() -or $proc.Path -ine $exe){throw 'Wrong owner'}
  $info=$option.Current
  if($info.ControlType -ne [Windows.Automation.ControlType]::ListItem -or !$info.IsEnabled -or !$info.Name.Contains($group)){throw 'Wrong option'}
  $field=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'ComboBox'
  if($field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -cne 'birch-ui'){throw 'Unexpected search'}
  if(!$field.Current.HasKeyboardFocus){$field.SetFocus(); Start-Sleep -Milliseconds 180}
  $down=[PreviewKeyboard]::Press($hwnd,$proc.Id,40)
  Write-Host "Diagnostic: combobox focus $($field.Current.HasKeyboardFocus), option offscreen $($info.IsOffscreen), Down delivered $down"
  if($down){
    Start-Sleep -Milliseconds 300
    $current=@(Get-LoginOptions 1)
    $highlight=$current[0].GetCurrentPropertyValue([Windows.Automation.SelectionItemPattern]::IsSelectedProperty)
    if($highlight -is [bool] -and $highlight -and [PreviewKeyboard]::Press($hwnd,$proc.Id,13)){
      Write-Host 'Diagnostic: confirmed highlighted single result by keyboard'
      Start-Sleep -Milliseconds 600
      return
    }
    $option=$current[0]
  }
  Write-Host 'Diagnostic: no keyboard selection, using the option invoke pattern'
  $scroll=$null
  if($option.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern,[ref]$scroll)){
    $scroll.ScrollIntoView()
    Start-Sleep -Milliseconds 400
  }
  $action=$option.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
  $action.Invoke()
  Start-Sleep -Milliseconds 470
}
function Read-RecordSet {
  $files=@(Get-ChildItem -LiteralPath $details -Filter '*.json' -File)
  if ($files.Count -ne 2 -or !(Test-Path -LiteralPath (Join-Path $data 'codex_accounts.sqlite'))){throw 'Expected two records'}
  foreach ($entry in $files) {
    $body=[IO.File]::ReadAllText($entry.FullName)
    if(!$body.Contains('ciphertext') -or $body -match 'offline-first-qa|offline-second-qa|JBSWY3DPEHPK3PXP|GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ') {throw 'Expected encrypted record'}
  }
  ($files.Name | Sort-Object) -join ','
}
function Confirm-Window([string]$kind) {
  if ($kind -eq 'cockpit'){
    $pidCondition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty,[int]$proc.Id)
    for($i=0;$i -lt 25;$i++){
      $windows=[Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children,$pidCondition)
      foreach($view in $windows) {
        if($view.Current.Name -ceq 'Codex OAuth' -and $view.Current.NativeWindowHandle -ne $script:window.Current.NativeWindowHandle) {
          $script:fixtureWebView=$view
          Confirm-Checkpoint 'a separate Codex OAuth window belongs to the same preview process'
          return
        }
      }
      Start-Sleep -Milliseconds 250
    }
    throw 'No separate local window'
  }
  for($i=0;$i -lt 40;$i++){
    $owned=@(Get-CimInstance Win32_Process -Filter "Name='msedge.exe' AND ParentProcessId=$($proc.Id)" | Where-Object { $_.ExecutablePath -ieq $edge })
    if($owned.Count -eq 1) {
      if($env:PREVIEW_FORM -eq 'missing' -and ($owned[0].CommandLine -notmatch '--disable-extensions(\s|$)' -or $owned[0].CommandLine -match '--load-extension')){throw 'Expected an extension-free launch'}
      $private=$owned[0].CommandLine -match '(?i)(?:^|\s)--inprivate(?:\s|$)'
      $new=$owned[0].CommandLine -match '(?:^|\s)--new-window(?:\s|$)'
      if(($kind -eq 'edge-private') -ne $private -or ($private -and !$new)){throw 'Incorrect window mode'}
      $edgeProcess=Get-Process -Id $owned[0].ProcessId -ErrorAction Stop
      if ($edgeProcess.Path -ine $edge) {throw 'Unexpected browser executable'}
      for($j=0;$j -lt 48;$j++){
        $edgeProcess.Refresh()
        if($edgeProcess.HasExited){throw 'Edge closed early'}
        if($edgeProcess.MainWindowHandle -ne [IntPtr]::Zero){
          $script:fixtureBrowser=$edgeProcess
          Confirm-Checkpoint "Microsoft Edge window opened by the preview with the requested mode $kind"
          return
        }
        Start-Sleep -Milliseconds 250
      }
      throw 'No Edge window'
    }
    Start-Sleep -Milliseconds 200
  }
  throw 'No matching child browser'
}
function Confirm-PreviewRegistration {
  $target=(Get-Item -LiteralPath $registration -ErrorAction Stop).GetValue('')
  if($target -notlike '*\Cockpit Tools Preview\EdgeHost\tools.cockpit.preview.json'){throw 'Unexpected manifest location'}
  $native=Get-Content -LiteralPath $target -Raw | ConvertFrom-Json
  if($native.name -cne 'tools.cockpit.preview' -or $native.path -ine $exe -or $native.type -cne 'stdio' -or
     $native.allowed_origins.Count -ne 1 -or $native.allowed_origins[0] -cne 'chrome-extension://dmmiammlogakijjligamlkondmoipiab/'){throw 'Unexpected registration'}
  if(Test-Path -LiteralPath $daily){throw 'Wrong registration'}
  if((Get-FileHash -LiteralPath $native.path).Hash -cne $hash){throw 'Binary changed'}
}
function Test-PreviewSetup {
  $script:step='open setup disclosure'
  Invoke-PreviewElement (Find-PreviewElement '^(配置 Edge 扩展|Set up Edge)$' 'Button|Group')
  $button=Find-PreviewElement '^(一键配置并打开 Edge|Configure and open Edge)$' 'Button'
  if(!$button.Current.IsEnabled -or (Get-Process -Name msedge -ErrorAction SilentlyContinue)){throw 'Unexpected initial setup state'}
  Confirm-Checkpoint 'Edge setup offered before importing any accounts'
  $script:step='configure from the packaged UI'
  Invoke-PreviewElement $button
  for($i=0;$i -lt 40 -and !(Test-Path -LiteralPath $registration);$i++){Start-Sleep -Milliseconds 150}
  Confirm-PreviewRegistration
  Confirm-Checkpoint 'one click registered only the preview executable for the packaged extension'
  $script:step='check extension management page'
  for($i=0;$i -lt 60;$i++){
    $children=@(Get-CimInstance Win32_Process -Filter "Name='msedge.exe' AND ParentProcessId=$($proc.Id)" | Where-Object { $_.ExecutablePath -ieq $edge })
    if($children.Count -eq 1){
      if($children[0].CommandLine -notmatch '(?:\s|")edge://extensions/?(?:"|\s|$)' -or $children[0].CommandLine -match 'https?://'){throw 'Unexpected setup target'}
      $browser=Get-Process -Id $children[0].ProcessId -ErrorAction Stop
      if($browser.MainWindowHandle -ne [IntPtr]::Zero -and $browser.Path -ieq $edge){break}
    }
    Start-Sleep -Milliseconds 250
  }
  if($i -ge 60){throw 'No setup window'}
  Confirm-Checkpoint 'preview launched Edge with the fixed extensions page'
  $script:step='check setup instructions'
  $null=Find-PreviewElement '在 Edge 扩展页启用开发人员模式|On the Edge extensions page, enable Developer mode' '' 50
  Confirm-Checkpoint 'packaged UI acknowledged opening the extension folder and displayed the installation steps'
}
function Test-ExtensionConnection([string]$phase){
  if($phase -ne 'missing'){Confirm-PreviewRegistration}
  $env:BUILD_FLAVOR='preview'
  # Exercise the existing status-only test with the eight packaged files in
  # place of the source extension. No extension settings or permissions changed.
  $scriptFile=Join-Path $env:RUNNER_TEMP 'packaged-status.cjs'
  $source=Get-Content -Raw -LiteralPath '.github/ci/password-manager-edge.cjs'
  $old="const extension = path.resolve('extensions/edge');"
  if(!$source.Contains($old)){throw 'Connection check changed'}
  $source=$source.Replace($old,"const extension = path.resolve(process.env.RUNNER_TEMP,'preview/resources/cockpit-edge');")
  $source=$source.Replace("'edge-receipts'","'edge-receipts-$phase'")
  if($phase -eq 'missing'){
    $start=$source.IndexOf("  if(receipt.connection!==")
    $end=$source.IndexOf("  await send('Emulation.setDeviceMetricsOverride'")
    if($start -le 0 -or $end -le $start){throw 'Unexpected setup diagnostic'}
    $source=$source.Substring(0,$start)+"  if(receipt.connection!=='error'||!receipt.repairVisible||receipt.privateAccess!=='off')throw Error('Missing setup was not diagnosed');"+$source.Substring($end)
  }
  Set-Content -LiteralPath $scriptFile -Value $source -Encoding utf8
  node $scriptFile
  if($LASTEXITCODE){throw 'No connection to the registered host'}
  $record=Get-Content -Raw -LiteralPath (Join-Path $env:RUNNER_TEMP "edge-receipts-$phase/edge-diagnostic.json") | ConvertFrom-Json
  if($phase -eq 'missing'){
    if(!$record.checked -or !$record.repairVisible -or $record.connection -cne 'error' -or $record.autofill -cne 'on' -or $record.privateAccess -cne 'off'){throw 'Missing host was not reported'}
    Confirm-Checkpoint 'before configuration the extension reported disconnected and offered repair'
    return
  }
  if(!$record.checked -or $record.nativeProtocol -ne 2 -or $record.nativeVersion -cne $meta.version -or $record.connection -cne 'on' -or
    $record.autofill -cne 'on' -or $record.privateAccess -cne 'off' -or $record.repairVisible -or $record.reloadVisible){throw 'Unexpected diagnostic'}
  Confirm-Checkpoint "packaged extension connected using the registered preview host $phase"
}
if($route -ne 'search' -or $mode -notin 'cockpit','edge'){throw 'Only run the two integrated fixtures'}
$localReceipt=Join-Path $env:RUNNER_TEMP 'local-flow.txt'
if(!(Test-Path -LiteralPath $localReceipt) -or (Get-Content -LiteralPath $localReceipt -Raw).Trim() -cne 'ready'){throw 'Provider unavailable'}
foreach($file in (Get-ChildItem -LiteralPath $env:FIXTURE_EXTENSION -File)){
  $packagedPath=Join-Path $package "resources/cockpit-edge/$($file.Name)"
  if((Get-FileHash $file.FullName).Hash -cne (Get-FileHash $packagedPath).Hash){throw 'Extension changed'}
}
function Confirm-SavedState([int]$expectedCode){
  $verify=Start-Process -FilePath $exe -ArgumentList '--verify-offline-store' -WorkingDirectory $package -WindowStyle Hidden -PassThru
  if(!$verify.WaitForExit(15000)){throw 'Reader timed out'}
  Write-Host "STORE independent reader result $($verify.ExitCode)"
  if($verify.ExitCode -ne $expectedCode){throw 'Unexpected records after process exit'}
}
function Invoke-OfflineContinue([string]$field){
  if($field -notin 'start','email','password','totp'){throw 'Unexpected local form'}
  if($mode -eq 'cockpit'){
    $frame=$script:fixtureWebView
    if($frame.Current.ProcessId -ne $proc.Id -or $frame.Current.NativeWindowHandle -eq $script:window.Current.NativeWindowHandle){throw 'Missing owned WebView'}
  }else{
    $browser=$script:fixtureBrowser
    $browser.Refresh()
    if($browser.HasExited -or $browser.Path -ine $edge){throw 'Missing owned browser'}
    $frame=[Windows.Automation.AutomationElement]::FromHandle($browser.MainWindowHandle)
    if($frame.Current.ProcessId -ne $browser.Id){throw 'Unexpected desktop owner'}
  }
  $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,"Offline QA continue $field")
  for($j=0;$j -lt 25;$j++){
    $items=$frame.FindAll([Windows.Automation.TreeScope]::Descendants,$filter)
    if($items.Count -eq 1 -and $items[0].Current.IsEnabled -and !$items[0].Current.IsOffscreen){break}
    Start-Sleep -Milliseconds 160
  }
  if($j -ge 25 -or $items[0].Current.ControlType -ne [Windows.Automation.ControlType]::Button){throw 'Missing local continue button'}
  $button=$items[0]
  # Moving UIA keyboard focus into WebView2 can blur its document. Invoke
  # the verified fixture button in place. The page still checks isTrusted,
  # document focus and visibility before it accepts the interaction.
  if($mode -eq 'edge'){
    $button.SetFocus()
    Start-Sleep -Milliseconds 180
    if(!$button.Current.HasKeyboardFocus){throw 'Local control did not receive focus'}
  }
  # Verify the actual foreground window before invoking an offline test control.
  # A PID by itself is insufficient when both top-level windows share a process.
  if($mode -eq 'cockpit'){
    $owner=[IntPtr]$frame.Current.NativeWindowHandle
    if($owner -eq [IntPtr]::Zero -or $frame.Current.Name -cne 'Codex OAuth'){throw 'Missing fixture owner'}
    if([PreviewKeyboard]::GetForegroundWindow() -ne $owner){
      $null=[PreviewKeyboard]::SetForegroundWindow($owner)
      Start-Sleep -Milliseconds 300
    }
    if([PreviewKeyboard]::GetForegroundWindow() -ne $owner){throw 'Local form not in foreground'}
    # A user clicks the visible button. Avoid UIA focus changes on the form.
    $pos=$button.GetClickablePoint()
    $hit=[Windows.Automation.AutomationElement]::FromPoint($pos)
    if(!$button.Equals($hit) -or $button.Current.IsOffscreen -or !$button.Current.IsEnabled){throw 'Visible button no longer at point'}
    if(![PreviewKeyboard]::ClickOffline($owner,$proc.Id,[int]$pos.X,[int]$pos.Y)){throw 'Could not confirm visible fixture control'}
  }else{
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  }
  Write-Host "Confirmed offline $field through the visible test button"
}
function Confirm-OfflineMenu {
  $frame=$script:fixtureWebView
  $owner=[IntPtr]$frame.Current.NativeWindowHandle
  if($mode -ne 'cockpit' -or $owner -eq [IntPtr]::Zero -or $frame.Current.Name -cne 'Codex OAuth' -or
     $frame.Current.ProcessId -ne $proc.Id -or [PreviewKeyboard]::GetForegroundWindow() -ne $owner){throw 'Missing local owner'}
  if(![PreviewKeyboard]::MenuAction($owner,$proc.Id,$false)){throw 'Missing Win32 menu'}
  Start-Sleep -Milliseconds 450
  if(![PreviewKeyboard]::MenuAction($owner,$proc.Id,$true)){throw 'Native copy not acknowledged'}
  Write-Host 'Native copy acknowledged under child focus'
  $fieldCondition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::IsPasswordProperty,$true)
  $field=$frame.FindAll([Windows.Automation.TreeScope]::Descendants,$fieldCondition)
  if($field.Count -ne 1 -or $field[0].Current.IsOffscreen){throw 'Missing local field'}
  $pos=$field[0].GetClickablePoint()
  if(![PreviewKeyboard]::ClickOffline($owner,$proc.Id,[int]$pos.X,[int]$pos.Y)){throw 'Field click failed'}
  Start-Sleep -Milliseconds 250
  Add-Type -AssemblyName System.Windows.Forms
  if([PreviewKeyboard]::GetForegroundWindow() -ne $owner -or !$field[0].Current.HasKeyboardFocus){throw 'Local field lost focus'}
  [Windows.Forms.SendKeys]::SendWait('^a'); Start-Sleep -Milliseconds 120; [Windows.Forms.SendKeys]::SendWait('^v')
}
function Confirm-LocalFlow {
  $script:step='local provider'
  $sequence=@('ready','selected','show-email','continue-email','matched-email','show-password','continue-password','matched-password','show-totp')
  if($env:PREVIEW_FORM -in 'hinted','paste'){$sequence=$sequence[0..1]+$sequence[5..8]}
  if($env:PREVIEW_FORM -eq 'paste'){$sequence=$sequence[0..3]+@('verified-paste')+$sequence[4..5]}
  if($env:PREVIEW_TIMING -eq 'rollover'){$sequence+=@('late-presented','fresh-period')}
  $sequence+=@('continue-totp','matched-totp','local-exchange')
  if($env:PREVIEW_FORM -eq 'landing'){$sequence=$sequence[0..1]+@('continue-start')+$sequence[2..($sequence.Length-1)]}
  $seen=0
  $lastOwner=''
  $resumed=$false
  for($i=0;$i -lt 300;$i++){
    $front=[PreviewKeyboard]::ForegroundProcess()
    $owner=if($mode -eq 'edge' -and $front -eq $script:fixtureBrowser.Id){'edge'}elseif($front -eq $proc.Id){'cockpit'}elseif(!$front){'none'}else{
      $other=(Get-Process -Id $front -ErrorAction SilentlyContinue).ProcessName
      if($other -in 'msedge','cockpit-tools','msedgewebview2','explorer','powershell','pwsh','conhost','WindowsTerminal','ApplicationFrameHost','ShellExperienceHost','SearchHost','cmd','node'){$other}else{'other'}
    }
    if($owner -ne $lastOwner){Write-Host "Foreground process: $owner";$lastOwner=$owner}
    if(!$resumed -and $seen -eq 1 -and $i -ge 20 -and $i -lt 80 -and $owner -eq 'edge'){
      $browser=$script:fixtureBrowser
      $browser.Refresh()
      if($browser.HasExited -or $browser.Path -ine $edge){throw 'Browser closed'}
      $frame=[Windows.Automation.AutomationElement]::FromHandle($browser.MainWindowHandle)
      if($frame.Current.ProcessId -ne $browser.Id){throw 'Unexpected browser owner'}
      foreach($label in 'Continue sign-in','继续登录'){
        $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$label)
        $buttons=$frame.FindAll([Windows.Automation.TreeScope]::Descendants,$filter)
        if($buttons.Count -ne 1){continue}
        $resume=$buttons[0]
        if($resume.Current.ControlType -ne [Windows.Automation.ControlType]::Button -or $resume.Current.IsOffscreen -or !$resume.Current.IsEnabled){continue}
        if($frame.Current.Name -notmatch 'Cockpit · (Opening sign-in|正在打开登录页)'){throw 'Unexpected launch title'}
        $resumed=$true
        Write-Host 'Visible Cockpit launch recovery offered before authorization'
        $resume.SetFocus()
        try{$resume.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()}
        catch [Windows.Automation.ElementNotAvailableException] { Write-Host 'Tab returned to foreground and advanced before invoke' }
        break
      }
    }
    $rows=@(Get-Content -LiteralPath $localReceipt)
    while($seen -lt $rows.Count){
      if($seen -ge $sequence.Count -or $rows[$seen] -cne $sequence[$seen]){throw 'Out-of-order provider step'}
      Write-Host "FLOW $seen $($sequence[$seen])"
      if($env:PREVIEW_FORM -eq 'paste' -and $rows[$seen] -eq 'continue-password'){Confirm-OfflineMenu}
      elseif($rows[$seen] -eq 'verified-paste'){Invoke-OfflineContinue 'password'}
      elseif($rows[$seen] -match '^continue-(start|email|password|totp)$'){Invoke-OfflineContinue $Matches[1]}
      $seen++
    }
    if($env:PREVIEW_FORM -eq 'missing' -and $seen -ge 3){
      if($seen -ne 3){throw 'The disconnected page advanced'}
      $script:step='waiting for Cockpit to show a disconnected launch'
      $notice=Find-PreviewElement '25 秒内未收到 Edge|Edge did not connect within 25 seconds' '' 1
      if($notice){
        $setup=Find-PreviewElement '^(一键配置并打开 Edge|Configure and open Edge)$' 'Button'
        if(!$setup.Current.IsEnabled){throw 'Setup is disabled'}
        if((Read-RecordSet) -cne $original){throw 'Selection changed'}
        $changed=@(Get-ChildItem -LiteralPath $details -Filter '*.json' -File | Where-Object { (Get-FileHash -LiteralPath $_.FullName).Hash -cne $prior[$_.Name] })
        if($changed.Count){throw 'An untouched login changed'}
        Write-Host 'PASS: Cockpit expanded setup and offered an enabled repair action. No credentials filled or records changed.'
        return
      }
    }
    if($seen -eq $sequence.Count){break}
    Start-Sleep -Milliseconds 250
  }
  if($seen -ne $sequence.Count){throw 'Did not reach local exchange'}
  $script:step='verify chosen encrypted file changed'
  for($i=0;$i -lt 100;$i++){
    $changed=@(Get-ChildItem -LiteralPath $details -Filter '*.json' -File | Where-Object { (Get-FileHash -LiteralPath $_.FullName).Hash -cne $prior[$_.Name] })
    if($changed.Count){break}
    Start-Sleep -Milliseconds 200
  }
  Start-Sleep -Seconds 2
  if((Read-RecordSet) -cne $original){throw 'Unexpected IDs after callback'}
  $changed=@(Get-ChildItem -LiteralPath $details -Filter '*.json' -File | Where-Object { (Get-FileHash -LiteralPath $_.FullName).Hash -cne $prior[$_.Name] })
  if($changed.Count -ne 1){throw 'Expected exactly one updated detail'}
  Write-Host 'FLOW only one encrypted record changed'
}
$registration='HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\tools.cockpit.preview'
$daily='HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\tools.cockpit.edge'
if($route -eq 'setup'){
  if((Test-Path -LiteralPath $registration) -or (Test-Path -LiteralPath $daily)){throw 'Expected clean VM'}
  Confirm-Checkpoint 'no existing browser host registrations for Cockpit'
  Test-ExtensionConnection 'missing'
}
$launches=switch($route){'search'{2} 'editor'{3} default{1}}
foreach($part in 1..$launches){
  $step="launch $part"
  $script:window=$null
  $env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $isolated ('webview-'+$part)
  $proc=Start-Process -FilePath $exe -WorkingDirectory $package -PassThru -WindowStyle Hidden
  try {
    for($i=0;$i -lt 90;$i++) {
      $proc.Refresh()
      if($proc.HasExited){throw 'Preview closed'}
      if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {break}
      Start-Sleep -Milliseconds 250
    }
    if($proc.MainWindowHandle -eq [IntPtr]::Zero -or $proc.Path -ine $exe){throw 'No owned window'}
    $script:window=[Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
    if($script:window.Current.ProcessId -ne $proc.Id){throw 'Unexpected process'}
    $step="open Codex $part"
    $nav='^\s*Codex(?:\s+Codex)?\s*$'
    $expand='^(Expand sidebar|展开侧边栏)$'
    $more='^(More Platforms|更多平台)$'
    $null=Find-PreviewElement "($nav|$expand|$more|^(Collapse sidebar|收起侧边栏)$)" 'Button' 75
    $null=[PreviewKeyboard]::SetForegroundWindow($proc.MainWindowHandle)
    # Wait for initial navigation and the main toolbar to settle.
    Start-Sleep -Milliseconds 2200
    if(!(Find-PreviewElement $nav 'Button' 1)){
      $toggle=Find-PreviewElement $expand 'Button' 1
      if($toggle){Invoke-PreviewElement $toggle; Write-Host 'Expanded classic sidebar'}
    }
    if(!(Find-PreviewElement $nav 'Button' 1)){
      $overflow=Find-PreviewElement $more 'Button' 1
      if($overflow){Invoke-PreviewElement $overflow; Write-Host 'Checked platform overflow menu'}
    }
    $step="paste shortcut $part"
    for($attemptNav=0;$attemptNav -lt 4;$attemptNav++) {
      $shortcut=Find-PreviewElement '^(Paste accounts|粘贴账号)$' 'Button' 1
      if($shortcut){break}
      Invoke-PreviewElement (Find-PreviewElement $nav 'Button')
      Start-Sleep -Milliseconds 1200
    }
    Invoke-PreviewElement (Find-PreviewElement '^(Paste accounts|粘贴账号)$' 'Button')
    Confirm-Checkpoint "opened packaged Codex and paste dialog $part"
    if($route -eq 'setup'){
      Test-PreviewSetup
      $step='verify connection with app running'
      Test-ExtensionConnection 'running'
      continue
    }
    $step="locate input $part"
    $box=Find-PreviewElement '(Paste one account|email----|每行|邮箱----|固定.*密钥)' 'Edit|Document'
    if($part -eq 1) {
      $step='invalid row'
      Set-PreviewInput $box ($one+"`n`nbirch-ui@example.invalid----incomplete")
      $null=Find-PreviewElement 'Select line 3 to edit|选中第 3 行' 'Button'
      $bad=Find-PreviewElement 'Import \d+ pending accounts|导入 \d+ 个待授权账号' 'Button'
      if($bad.Current.IsEnabled){throw 'Invalid input allowed'}
      Confirm-Checkpoint 'line three identified and invalid write blocked'
    }
    $step="enter three rows $part"
    $rows=if($part -eq 1){@($one,$two,$one)}else{@($two,$one,$two)}
    Set-PreviewInput $box ($rows -join "`r`n`r`n")
    $submit=Find-PreviewElement 'Import 2 pending accounts|导入 2 个待授权账号' 'Button'
    if(!$submit.Current.IsEnabled){throw 'Valid import disabled'}
    Confirm-Checkpoint "two unique records from three non-empty rows $part"
    if($part -eq 1){
      $step='choose group'
      Invoke-PreviewElement (Find-PreviewElement 'Account Groups.*(Ungrouped|Unassigned)|账号分组.*未分组' 'Button|Group')
      $step='create group'
      Set-PreviewInput (Find-PreviewElement 'Enter group name|输入分组名称' 'Edit') $group
      Invoke-PreviewElement (Find-PreviewElement '^(Create|创建)$' 'Button')
      $null=Find-PreviewElement 'Preview test group'
      Confirm-Checkpoint 'created import group'
    }
    if($route -in 'recent','direct'){
      if(Get-Process -Name msedge -ErrorAction SilentlyContinue){throw 'Expected a clean runner'}
      $localCaption='^(在 Cockpit 中登录|Sign in with Cockpit)$'
      $openCaption='^(在浏览器中打开|Open in Browser)$'
      $windowLabel='授权窗口|Sign-in window'
      if($route -eq 'recent'){
        $step='save without launching'
        Invoke-PreviewElement (Find-PreviewElement 'Import 2 pending accounts|导入 2 个待授权账号' 'Button')
        $accountLabel='Recently saved accounts|刚保存的账号'
        $null=Find-PreviewElement $accountLabel 'ComboBox'
        if((Get-LaunchButton $localCaption).Current.IsEnabled){throw 'No implicit choice permitted'}
        Confirm-Checkpoint 'two recently saved accounts require a deliberate choice before launching'
      } else {
        $accountLabel='保存后授权哪个账号|Account to authorize after saving'
        if(Find-PreviewElement $windowLabel 'ComboBox' 1){throw 'Unexpected default account'}
        Confirm-Checkpoint 'multi-account import defaults to save without opening a window'
      }
      $step='pick the second distinct account'
      Move-PreviewChoice $accountLabel 2
      $null=Find-PreviewElement $windowLabel 'ComboBox'
      $directCaption='^(保存 2 个账号并授权第 3 行|Save 2 accounts and authorize line 3)$'
      if($route -eq 'direct'){$null=Find-PreviewElement $directCaption 'Button'}
      elseif(!(Get-LaunchButton $localCaption).Current.IsEnabled){throw 'No chosen account'}
      Confirm-Checkpoint 'chose the second distinct account after a blank line'
      $step="select the window for $route $mode"
      $moves=@{'cockpit'=0;'edge'=1;'edge-private'=2}
      Move-PreviewChoice $windowLabel $moves[$mode]
      $caption=if($route -eq 'direct'){$directCaption}elseif($mode -eq 'cockpit'){$localCaption}else{$openCaption}
      $launch=Get-LaunchButton $caption
      if(!$launch.Current.IsEnabled){throw 'Launch disabled'}
      if(Get-Process -Name msedge -ErrorAction SilentlyContinue){throw 'Unrequested Edge launch'}
      $owned=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty,[int]$proc.Id)
      if(@([Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children,$owned) | Where-Object {$_.Current.Name -ceq 'Codex OAuth'}).Count){throw 'Unrequested local launch'}
      Confirm-Checkpoint 'no sign-in window before explicit confirmation'
      $step="confirm $route $mode"
      Invoke-PreviewElement $launch
      $step='check dialog identity'
      Confirm-AccountChoice
      $step='check saved records'
      $null=Read-RecordSet
      Confirm-Checkpoint 'two encrypted records with SQLite index'
      $step="check $route window $mode"
      Confirm-Window $mode
      continue
    }
    $step="save two $part"
    Invoke-PreviewElement (Find-PreviewElement 'Import 2 pending accounts|导入 2 个待授权账号' 'Button')
    $null=Find-PreviewElement 'Recently saved accounts|刚保存|最近保存|本次保存|选择一个账号登录|Choose an account to sign in'
    $step="verify encrypted records $part"
    $records=Read-RecordSet
    if($part -eq 1){$original=$records}
    elseif($original -cne $records){throw 'Record IDs changed'}
    Confirm-Checkpoint "two encrypted records with stable IDs and SQLite index $part"
    if($route -eq 'editor' -and $part -eq 1){continue}
    if($route -in 'editor','search'){
      $step='account picker'
      Invoke-PreviewElement (Find-PreviewElement '^OAuth (Authorization|授权)$' 'Button')
      $null=Find-PreviewElement '^(选择浏览器|Choose a browser)$' 'Button'
      Start-Sleep -Milliseconds 900
      $search=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'Edit|ComboBox'
      $step='group search'
      Set-PreviewInput $search $group
      $groupItems=@(Get-LoginOptions 2)
      Confirm-Checkpoint 'group search returned both imported records'
      $step='email search'
      $search=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'ComboBox'
      Set-PreviewInput $search 'birch-ui'
      $single=@(Get-LoginOptions 1)
      Confirm-Checkpoint 'email search narrowed the group to one result'
      $step='select the single result'
      for($selectTry=0;$selectTry -lt 4;$selectTry++){
        if($selectTry){
          $field=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'ComboBox'
          Set-PreviewInput $field "birch-ui$(' '*$selectTry)"
          $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('birch-ui')
          Start-Sleep -Milliseconds 130
          $single=@(Get-LoginOptions 1)
        }
        try {
          Select-PreviewOption $single[0]
        } catch [Windows.Automation.ElementNotAvailableException] {
          Write-Host 'Diagnostic: stale option during selection'
        } catch [System.Management.Automation.MethodInvocationException] {
          if($_.Exception.InnerException -isnot [Windows.Automation.ElementNotAvailableException]){throw}
          Write-Host 'Diagnostic: stale option during invocation'
        }
        if(Find-PreviewElement 'Change account|更换账号' 'Button' 1){break}
        Start-Sleep -Milliseconds 500
        if(Find-PreviewElement 'Change account|更换账号' 'Button' 1){break}
      }
      $null=Find-PreviewElement 'Change account|更换账号' 'Button'
      Confirm-AccountChoice
      Confirm-Checkpoint "selected a saved account on launch $part"
      if($route -eq 'editor'){
        $step='edit selected record'
        Invoke-PreviewElement (Find-PreviewElement '^(Edit login details|编辑登录信息)$' 'Button')
        $note=Find-PreviewElement '其他备注|Other notes|Other Notes|Other note' 'Edit|Document'
        $marker='Preview note saved on second launch'
        if($part -eq 2){
          Set-PreviewInput $note $marker
          Invoke-PreviewElement (Find-PreviewElement '^(Save|保存)$' 'Button')
          Start-Sleep -Milliseconds 500
          if(Find-PreviewElement '其他备注|Other notes|Other note' 'Edit|Document' 1){throw 'Editor did not close'}
          Confirm-Checkpoint 'saved a note without editing credentials'
        }else{
          if($note.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -cne $marker){throw 'Note did not persist'}
          Invoke-PreviewElement (Find-PreviewElement '^(Cancel|取消)$' 'Button')
          Confirm-Checkpoint 'saved note survived another process restart and duplicate import'
        }
        $step='test vector'
        $toggle=Find-PreviewElement '^(Current code|当前验证码)$' 'Button'
        if(Find-PreviewElement '^\d{6}$' 'Text' 1) {throw 'Unexpected revealed code'}
        Confirm-Checkpoint "code hidden before explicit reveal $part"
        Invoke-PreviewElement $toggle
        $verified=@{}
        $sawHidden=$false
        $startedPeriod=$null
        $sawNext=$false
        $watch=[Diagnostics.Stopwatch]::StartNew()
        while($watch.Elapsed.TotalSeconds -lt 66){
          $seconds=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
          $period=[math]::Floor($seconds/30)
          if($part -eq 2 -and $null -ne $startedPeriod -and $period -eq $startedPeriod -and $seconds%30 -in 28,29) {
            $visible=Find-PreviewElement '^\d{6}$' 'Text' 1
            if([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() -eq $seconds){
              if($visible){throw 'Old code was visible near expiry'}
              # Chromium may omit the aria-hidden placeholder.
              if(Find-PreviewElement '^(Current code|当前验证码)$' 'Button' 1){$sawHidden=$true}
            }
          }
          if(($seconds%30) -in (1..25)){
            $key=[Text.Encoding]::ASCII.GetBytes('12345678901234567890')
            $hmac=[Security.Cryptography.HMACSHA1]::new($key)
            $raw=[BitConverter]::GetBytes([long][math]::Floor($seconds/30))
            [Array]::Reverse($raw)
            $hashBytes=$hmac.ComputeHash($raw)
            $hmac.Dispose()
            $offset=$hashBytes[19] -band 15
            $bytes=[byte[]]$hashBytes[$offset..($offset+3)]
            [Array]::Reverse($bytes)
            $expected=(([BitConverter]::ToUInt32($bytes,0) -band 0x7fffffff)%1000000).ToString('D6')
            $shown=Find-PreviewElement ('^'+$expected+'$') 'Text' 1
            $timer=Find-PreviewElement ('^'+(30-$seconds%30)+'(s| 秒|秒)$') 'Text' 1
            if($shown -and $timer){
              if($null -eq $startedPeriod){$startedPeriod=$period}
              $verified[$seconds]=$true
              if($period -gt $startedPeriod -and $sawHidden){$sawNext=$true}
            }
            if($verified.Count -ge 2 -and ($part -eq 3 -or $sawNext)){break}
          }
          Start-Sleep -Milliseconds 220
        }
        if($verified.Count -lt 2){throw 'Expected independent code and timer'}
        Confirm-Checkpoint "independent public vector and countdown matched on two ticks $part"
        if($part -eq 2) {
          if(!$sawHidden -or !$sawNext){throw 'Incomplete rollover'}
          Confirm-Checkpoint 'old value not displayed near expiry and next period matched independently'
        }
        $step='switch account'
        Invoke-PreviewElement (Find-PreviewElement 'Change account|更换账号' 'Button')
        $null=Find-PreviewElement 'Pending account|待授权账号|Enter an email or search' 'Edit|ComboBox'
        if(Find-PreviewElement '^\d{6}$' 'Text' 1) {throw 'Stale code'}
        Confirm-Checkpoint 'switching accounts cleared the displayed code'
        continue
      }
      $step='browser settings'
      $null=Find-PreviewElement '^(选择浏览器|Choose a browser)$' 'Button'
      if($part -eq 1){
        Invoke-PreviewElement (Find-PreviewElement '^(选择浏览器|Choose a browser)$' 'Button')
        $radio=Find-PreviewElement '^Microsoft Edge$' 'RadioButton'
        Invoke-PreviewElement $radio
        $remember=Find-PreviewElement '^(记住此账号的选择|Remember for this account)$' 'CheckBox'
        if($remember.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne 'On') {Invoke-PreviewElement $remember}
        if($remember.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne 'On'){throw 'Preference was not checked'}
        $step='close chooser and wait for preference write'
        Invoke-PreviewElement (Find-PreviewElement '^(选择浏览器|Choose a browser)$' 'Button')
        Start-Sleep -Milliseconds 1000
        if(Find-PreviewElement '^Microsoft Edge$' 'RadioButton' 1){throw 'Chooser did not close'}
        Confirm-Checkpoint 'selected installed Microsoft Edge and saved this account preference'
      }
      $step='check three enabled window choices'
      foreach($caption in '^(用 Microsoft Edge 打开|Open in Microsoft Edge)$','^Microsoft Edge InPrivate$','^(在 Cockpit 中登录|Sign in with Cockpit)$'){
        $control=Find-PreviewElement $caption 'Button'
        if(!$control.Current.IsEnabled){throw 'Disabled mode'}
      }
      Confirm-Checkpoint "all three launch controls enabled for the selected record $part"
      if($part -eq 2){
        Confirm-Checkpoint 'remembered Microsoft Edge on a new webview after process restart'
        $step="open requested offline window $mode"
        if($mode -ne 'cockpit' -and (Get-Process -Name msedge -ErrorAction SilentlyContinue)){throw 'Edge already running'}
        $label=switch($mode){
          'cockpit'{'^(在 Cockpit 中登录|Sign in with Cockpit)$'}
          'edge'{'^(用 Microsoft Edge 打开|Open in Microsoft Edge)$'}
          'edge-private'{'^Microsoft Edge InPrivate$'}
        }
        $prior=@{}
        foreach($f in (Get-ChildItem -LiteralPath $details -Filter '*.json' -File)){$prior[$f.Name]=(Get-FileHash -LiteralPath $f.FullName).Hash}
        Invoke-PreviewElement (Get-LaunchButton $label)
        Confirm-Window $mode
        Confirm-LocalFlow
      }
    }
  } catch {
    Write-Host "Failure at $step type $($_.Exception.GetType().Name) inner $($_.Exception.InnerException?.GetType().Name) line $($_.InvocationInfo.ScriptLineNumber)"
    if($script:window) {
      $controls=@(Get-Controls)
      $counts=$controls | ForEach-Object { $_.Current.ControlType.ProgrammaticName } | Group-Object | ForEach-Object { "$($_.Name)=$($_.Count)" }
      Write-Host "UI counts $($counts -join ',')"
      foreach($known in '选择浏览器','Microsoft Edge','Microsoft Edge InPrivate','用 Microsoft Edge 打开','在 Cockpit 中登录','记住此账号的选择','配置 Edge','授权窗口','刚保存的账号','保存后授权哪个账号','本次登录账号','在浏览器中打开','保存 2 个账号并授权第 1 行','保存 2 个账号并授权第 3 行','刷新授权链接','更换账号','打开浏览器'){
        $matchesFound=@($controls|Where-Object { $_.Current.Name -ceq $known })
        if($matchesFound.Count){Write-Host "Known UI $known $($matchesFound.Count)"}
      }
    }
    throw 'Packaged UI test incomplete'
  } finally {
    $proc.Refresh()
    if(!$proc.HasExited -and $proc.Path -ieq $exe){$proc.Kill();$null=$proc.WaitForExit(7000)}
    Start-Sleep -Seconds 2
  }
  if(!$proc.HasExited){throw 'Preview did not close'}
  if($part -eq 1){Confirm-SavedState 10}
  elseif($env:PREVIEW_FORM -eq 'missing'){
    # The existing independent reader checks pending claims on first read and
    # completed claims on subsequent reads. Keep the first ID receipt and run
    # the pending assertions again against the unmodified encrypted files.
    $marker=Join-Path $data 'offline-id-check'
    $before=(Get-FileHash -LiteralPath $marker).Hash
    if((Read-RecordSet) -cne $original){throw 'Unexpected files after restart'}
    Move-Item -LiteralPath $marker -Destination (Join-Path $data 'original-id-receipt')
    Confirm-SavedState 10
    if((Get-FileHash -LiteralPath $marker).Hash -cne $before){throw 'Unexpected identities after restart'}
    $trace=@(Get-Content -LiteralPath (Join-Path $env:RUNNER_TEMP 'offline-ui-events.txt'))
    if(!($trace -match '^email-.*-blank$') -or ($trace -match '-filled$|^worker-')){throw 'Expected an untouched email form without a worker'}
    Write-Host 'Verified both pending identities, untouched email form and disconnected launch after restart.'
  }else{Confirm-SavedState 0}
}
if($route -eq 'setup'){
  if(!$proc.HasExited){throw 'Preview did not stop'}
  Test-ExtensionConnection 'closed'
  if(Test-Path -LiteralPath $details){if(@(Get-ChildItem -LiteralPath $details -Filter '*.json').Count){throw 'Not an empty preview'}}
  Confirm-Checkpoint 'no accounts imported during setup and no InPrivate permission granted'
}
$expectedChecks=@{editor=28;search=21;direct=10;recent=10;setup=10}
if($checks -ne $expectedChecks[$route]){throw 'A required step was skipped'}
if($env:PREVIEW_FORM -eq 'missing') {
  if(@(Get-Content -LiteralPath $localReceipt).Count -ne 3){throw 'Unexpected provider progress'}
  Write-Host 'Complete: missing extension in offline Edge, setup visible and both saved records unchanged after restart.'
  return
}
"Complete: $checks checks. Local forms, callback, PKCE, saved identity and unchanged other account verified. No external sign-in."

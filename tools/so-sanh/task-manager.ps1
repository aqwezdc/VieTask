# So VieTask với Task Manager của Windows trên cùng một máy: bộ nhớ, CPU, thời
# gian mở và dung lượng. Mỗi ứng dụng chạy một mình, cửa sổ mở, danh sách tiến
# trình cập nhật mỗi giây, rồi thu nhỏ. Chạy lần lượt ba vòng.
#
#   ./tools/so-sanh/task-manager.ps1 -VieTask duong-dan\argus.exe
param(
  [Parameter(Mandatory)] [string] $VieTask,
  [int] $Rounds = 3,
  [int] $Settle = 20,
  [int] $Seconds = 30
)
$ErrorActionPreference = "Stop"
$cores = [Environment]::ProcessorCount
Add-Type -Namespace SoSanh -Name User32 -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(System.IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("kernel32.dll")] static extern System.IntPtr OpenProcess(uint access, bool inherit, int id);
[DllImport("kernel32.dll")] static extern bool CloseHandle(System.IntPtr handle);
[DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(System.IntPtr process, out ulong cycles);
public static ulong Cycles(int id) {
  System.IntPtr process = OpenProcess(0x1000, false, id);
  ulong cycles = 0;
  if (process != System.IntPtr.Zero) { QueryProcessCycleTime(process, out cycles); CloseHandle(process); }
  return cycles;
}
// Số chu kỳ một luồng dùng trong một giây khi chạy hết sức.
public static double CyclesPerSecond() {
  int me = System.Diagnostics.Process.GetCurrentProcess().Id;
  var clock = System.Diagnostics.Stopwatch.StartNew();
  ulong before = Cycles(me);
  while (clock.ElapsedMilliseconds < 2000) { }
  return (Cycles(me) - before) / clock.Elapsed.TotalSeconds;
}
'@

# Bộ nhớ riêng đang nằm trong RAM (cột "Memory" của Task Manager), cả các tiến
# trình con.
function Get-Family([int] $id) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId
  $family = @($id)
  do {
    $more = @($all | Where-Object { $_.ParentProcessId -in $family -and $_.ProcessId -notin $family } | ForEach-Object ProcessId)
    $family += $more
  } while ($more.Count)
  $family
}
function Get-PrivateMB([int[]] $ids) {
  $sum = 0
  Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $_.IDProcess -in $ids } | ForEach-Object { $sum += $_.WorkingSetPrivate }
  $sum / 1MB
}
# Đếm theo chu kỳ: bộ đếm giờ CPU thường bỏ sót việc ngắn hơn một nhịp đồng hồ,
# Task Manager khi đó hiện 0.
$rate = [SoSanh.User32]::CyclesPerSecond()
function Get-CpuSeconds([int[]] $ids) {
  $sum = 0.0
  foreach ($id in $ids) { $sum += [SoSanh.User32]::Cycles($id) }
  $sum / $rate
}
function Measure-Phase([int[]] $ids) {
  $before = Get-CpuSeconds $ids
  $clock = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep $Seconds
  $cpu = (Get-CpuSeconds $ids) - $before
  [pscustomobject]@{ Cpu = 100 * $cpu / $clock.Elapsed.TotalSeconds / $cores; Ram = Get-PrivateMB $ids }
}
function Measure-App([string] $name, [string] $exe) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $process = Start-Process $exe -PassThru
  while ($true) {
    $process.Refresh()
    if ($process.HasExited) { throw "$name đã thoát với mã $($process.ExitCode)" }
    if ($process.MainWindowHandle -ne 0) { break }
    if ($clock.Elapsed.TotalSeconds -gt 60) { throw "$name không mở cửa sổ" }
    Start-Sleep -Milliseconds 10
  }
  $opened = $clock.ElapsedMilliseconds
  [void][SoSanh.User32]::SetForegroundWindow($process.MainWindowHandle)
  Start-Sleep $Settle
  $ids = Get-Family $process.Id
  $open = Measure-Phase $ids
  $process.Refresh()
  [void][SoSanh.User32]::ShowWindowAsync($process.MainWindowHandle, 6)
  Start-Sleep 10
  $small = Measure-Phase $ids
  $row = [pscustomobject]@{
    App = $name; Open = $opened
    Ram = $open.Ram; Cpu = $open.Cpu; RamMin = $small.Ram; CpuMin = $small.Cpu
  }
  Stop-Process -Id $ids -Force -ErrorAction SilentlyContinue
  Start-Sleep 3
  $row
}

$taskmgr = Join-Path $env:SystemRoot "System32\Taskmgr.exe"
# Mở bản đầy đủ một lần, như người dùng bấm "More details"; nó nhớ cho lần sau.
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$first = Start-Process $taskmgr -PassThru
Start-Sleep 6
$first.Refresh()
if ($first.MainWindowHandle -ne 0) {
  $window = [Windows.Automation.AutomationElement]::FromHandle($first.MainWindowHandle)
  $find = { param($name) $window.FindFirst("Descendants", [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)) }
  $more = & $find "More details"
  if ($more) { $more.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep 3 }
  "Task Manager bản đầy đủ: $([bool](& $find 'Fewer details'))"
  # Nó có đang cập nhật không: đọc các con số hai lần.
  $read = { @($window.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ -match "[0-9][.,0-9]* ?(%|MB)" } | Select-Object -First 14) -join " | " }
  & $read; Start-Sleep 4; & $read
  [void]$first.CloseMainWindow()
  Start-Sleep 3
}
Stop-Process -Id $first.Id -Force -ErrorAction SilentlyContinue
$rows = foreach ($round in 1..$Rounds) {
  Measure-App "Task Manager" $taskmgr
  Measure-App "VieTask" $VieTask
}
$culture = [Globalization.CultureInfo]::InvariantCulture
"Máy: $((Get-CimInstance Win32_OperatingSystem).Caption), $cores luồng CPU, $(@(Get-Process).Count) tiến trình, card: $((Get-CimInstance Win32_VideoController).Name -join ', ')"
$rows | ForEach-Object {
  [string]::Format($culture, "{0,-13} mở {1,5} ms | cửa sổ mở: RAM {2,6:0.0} MB, CPU {3:0.000} % | thu nhỏ: RAM {4,6:0.0} MB, CPU {5:0.000} %", $_.App, $_.Open, $_.Ram, $_.Cpu, $_.RamMin, $_.CpuMin)
}
"Trung vị:"
foreach ($group in $rows | Group-Object App) {
  $median = { param($key) $sorted = @($group.Group.$key | Sort-Object); $sorted[[int][math]::Floor($sorted.Count / 2)] }
  [string]::Format($culture, "{0,-13} mở {1,5} ms | RAM {2:0.0} MB, CPU {3:0.000} % | thu nhỏ RAM {4:0.0} MB, CPU {5:0.000} %", $group.Name, (& $median Open), (& $median Ram), (& $median Cpu), (& $median RamMin), (& $median CpuMin))
}
[string]::Format($culture, "Dung lượng: Taskmgr.exe {0:0.0} MB, VieTask {1:0.0} MB", (Get-Item $taskmgr).Length / 1MB, (Get-Item $VieTask).Length / 1MB)

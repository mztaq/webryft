param([int]$ProcessId,[string]$Output)
$ErrorActionPreference='Stop'
$app=Get-Process -Id $ProcessId
if ($app.ProcessName -notin @('cefclient','servoshell')) {throw 'Only owned standalone engine windows may be captured'}
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class WebryftEngineImage {
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint f);
}
'@
$rect=New-Object WebryftEngineImage+Rect
[WebryftEngineImage]::GetWindowRect($app.MainWindowHandle,[ref]$rect) | Out-Null
if ($rect.Right-$rect.Left -lt 100 -or $rect.Bottom-$rect.Top -lt 100) {throw 'Missing engine window'}
$bitmap=New-Object Drawing.Bitmap ($rect.Right-$rect.Left),($rect.Bottom-$rect.Top)
$graphics=[Drawing.Graphics]::FromImage($bitmap);$dc=$graphics.GetHdc()
try {if (![WebryftEngineImage]::PrintWindow($app.MainWindowHandle,$dc,2)) {throw 'Engine screenshot failed'}}
finally {$graphics.ReleaseHdc($dc)}
$bitmap.Save($Output,[Drawing.Imaging.ImageFormat]::Png);$graphics.Dispose();$bitmap.Dispose()
$processes=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CommandLine)
$ids=@([uint32]$app.Id)
do {$children=@($processes|Where-Object {$_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids}|Select-Object -ExpandProperty ProcessId);$ids+=$children}while($children.Count -gt 0)
$members=@(Get-Process -Id $ids -ErrorAction SilentlyContinue)
[ordered]@{appWorkingMiB=$app.WorkingSet64/1MB;appPrivateMiB=$app.PrivateMemorySize64/1MB;treeWorkingMiB=($members|Measure-Object WorkingSet64 -Sum).Sum/1MB;treePrivateMiB=($members|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB;processes=$members.Count;noSandboxArguments=@($processes|Where-Object {$_.ProcessId -in $ids -and $_.CommandLine -match '--no-sandbox'}).Count;scope='One post-workload sample; shared resident pages can be double-counted.'}|ConvertTo-Json

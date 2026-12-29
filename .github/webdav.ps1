# Shows what the WebDAV client of Windows and a server do with file dates.
param($Name, $Port, $Folder)
$old = [datetime]'2020-10-08T10:00:00Z'; $older = [datetime]'2019-01-02T10:00:00Z'
Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("kernel32", SetLastError=true, CharSet=CharSet.Unicode)] public static extern bool ReplaceFileW(string a, string b, string c, uint f, IntPtr x, IntPtr y);'
function Show($what) {
  foreach ($root in 'N:', $Folder) { foreach ($i in Get-ChildItem "$root\t" -File) {
    '{0,-34} {1,-14} {2,-14} {3,5} created {4:u} modified {5:u}' -f $what, $root.Split('\')[-1], $i.Name, $i.Length, $i.CreationTimeUtc, $i.LastWriteTimeUtc } }
}
function Give($file) { try { [IO.File]::SetCreationTimeUtc($file, $older); [IO.File]::SetLastWriteTimeUtc($file, $old); 'set dates: ok' } catch { "set dates: $_" } }
"=== $Name"
New-Item -ItemType Directory "$Folder\t" -Force | Out-Null
foreach ($n in 'swap', 'write', 'replace') {
  Set-Content "$Folder\t\$n.jpg" 'old content' -NoNewline
  Give "$Folder\t\$n.jpg"
}
net use N: "http://127.0.0.1:$Port/" /persistent:no
if ($LASTEXITCODE) { return }
Show 'start'
# As the app does it: a finished copy with the old dates takes the place of the photo.
[IO.File]::Copy('N:\t\swap.jpg', 'N:\t\new.jpg'); [IO.File]::WriteAllText('N:\t\new.jpg', 'new')
Give 'N:\t\new.jpg'; Show 'finished copy'
Move-Item N:\t\swap.jpg N:\t\swap.jpg_original; Move-Item N:\t\new.jpg N:\t\swap.jpg
Give 'N:\t\swap.jpg'
[IO.File]::WriteAllText('N:\t\new2.jpg', 'new')
$ok = [W.K]::ReplaceFileW('N:\t\replace.jpg', 'N:\t\new2.jpg', 'N:\t\replace.jpg_original', 0, 0, 0)
"ReplaceFileW: $ok, error $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
# Into the original
$f = [IO.File]::Open('N:\t\write.jpg', 'Open', 'ReadWrite', 'Read')
$f.Write([Text.Encoding]::ASCII.GetBytes('new'), 0, 3); $f.SetLength(3)
"on the server before the flush: $((Get-Item $Folder\t\write.jpg).Length) bytes"
try { $f.Flush($true); 'flush: ok' } catch { "flush: $_" }
"on the server after the flush: $((Get-Item $Folder\t\write.jpg).Length) bytes"
$f.Dispose()
"on the server after closing: $((Get-Item $Folder\t\write.jpg).Length) bytes"
Give 'N:\t\write.jpg'
Show 'after both ways'
Start-Sleep 70
Show '70 s later'
# The server goes away during a write.
$f = [IO.File]::Open('N:\t\write.jpg', 'Open', 'ReadWrite', 'Read')
$f.Write([Text.Encoding]::ASCII.GetBytes('cut off'), 0, 7)
Get-NetTCPConnection -LocalPort $Port -State Listen | ForEach-Object { Stop-Process $_.OwningProcess -Force }
try { $f.Flush($true); 'server gone, flush: ok' } catch { "server gone, flush: $_" }
try { $f.Dispose(); 'server gone, close: ok' } catch { "server gone, close: $_" }
try { "server gone, read again: $([IO.File]::ReadAllText('N:\t\write.jpg'))" } catch { "server gone, read again: $_" }
"on the server: $(Get-Content $Folder\t\write.jpg)"
net use N: /delete /y

# Closes leftover "voidforge-gui.exe - Error del sistema" hard-error dialogs (WM_CLOSE) in the interactive session.
Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class D { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); }'
$n = 0
for ($i = 0; $i -lt 20; $i++) { $h = [D]::FindWindow($null, "voidforge-gui.exe - Error del sistema"); if ($h -eq [IntPtr]::Zero) { break }; [void][D]::PostMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); $n++; Start-Sleep -Milliseconds 400 }
"closed $n" | Set-Content C:\voidforge\dismiss.log

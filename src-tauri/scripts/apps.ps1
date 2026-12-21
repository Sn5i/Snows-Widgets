param(
  [string]$Mode = 'icon',
  [string]$Target = '',
  [string]$OutDir = ''
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
if (-not (Test-Path -LiteralPath $OutDir)) { New-Item -ItemType Directory -Path $OutDir -Force | Out-Null }

$src = @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class IconX {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct SHFILEINFO {
    public IntPtr hIcon;
    public int iIcon;
    public uint dwAttributes;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string szDisplayName;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string szTypeName;
  }

  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  static extern IntPtr SHGetFileInfo(string path, uint attr, ref SHFILEINFO fi, uint cb, uint flags);

  [DllImport("shell32.dll", CharSet = CharSet.Unicode, EntryPoint = "SHGetFileInfo")]
  static extern IntPtr SHGetFileInfoPidl(IntPtr pidl, uint attr, ref SHFILEINFO fi, uint cb, uint flags);

  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  static extern int SHParseDisplayName(string name, IntPtr bc, out IntPtr pidl, uint sfgaoIn, out uint sfgaoOut);

  [DllImport("shell32.dll")]
  static extern int SHGetImageList(int list, ref Guid riid, out IImageList ppv);

  [DllImport("user32.dll")]
  static extern bool DestroyIcon(IntPtr h);

  [ComImport, Guid("46EB5926-582E-4017-9FDF-E8998DAA0950"),
   InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IImageList {
    [PreserveSig] int Add(IntPtr a, IntPtr b, ref int c);
    [PreserveSig] int ReplaceIcon(int i, IntPtr h, ref int p);
    [PreserveSig] int SetOverlayImage(int a, int b);
    [PreserveSig] int Replace(int i, IntPtr a, IntPtr b);
    [PreserveSig] int AddMasked(IntPtr a, int c, ref int p);
    [PreserveSig] int Draw(IntPtr p);
    [PreserveSig] int Remove(int i);
    [PreserveSig] int GetIcon(int i, int flags, ref IntPtr picon);
  }

  public static void Save(string path, string outPath) {
    IntPtr h = IntPtr.Zero;
    IntPtr pidl = IntPtr.Zero;
    SHFILEINFO fi = new SHFILEINFO();
    IntPtr r;
    bool isShell = path.StartsWith("shell:", StringComparison.OrdinalIgnoreCase);

    if (isShell) {
      uint attrs;
      if (SHParseDisplayName(path, IntPtr.Zero, out pidl, 0, out attrs) != 0) throw new Exception("parse failed");
      // SHGFI_PIDL (0x8) | SHGFI_SYSICONINDEX (0x4000)
      r = SHGetFileInfoPidl(pidl, 0, ref fi, (uint)Marshal.SizeOf(fi), 0x4008);
    } else {
      r = SHGetFileInfo(path, 0, ref fi, (uint)Marshal.SizeOf(fi), 0x4000);
    }

    if (r != IntPtr.Zero) {
      Guid iid = new Guid("46EB5926-582E-4017-9FDF-E8998DAA0950");
      IImageList list;
      // 4 = SHIL_JUMBO (256x256)
      if (SHGetImageList(4, ref iid, out list) == 0) {
        list.GetIcon(fi.iIcon, 1, ref h); // ILD_TRANSPARENT
      }
    }
    if (pidl != IntPtr.Zero) Marshal.FreeCoTaskMem(pidl);

    if (h == IntPtr.Zero && !isShell) {
      SHFILEINFO f2 = new SHFILEINFO();
      SHGetFileInfo(path, 0, ref f2, (uint)Marshal.SizeOf(f2), 0x100); // SHGFI_ICON
      h = f2.hIcon;
    }
    if (h == IntPtr.Zero) throw new Exception("No icon found");

    using (Icon ic = Icon.FromHandle(h))
    using (Bitmap bmp = ic.ToBitmap()) {
      // Programs without a big icon come back as a small one in the corner of an empty 256 px
      // image, which shows as a dot. Crop to the visible part in that case.
      int x0 = bmp.Width, y0 = bmp.Height, x1 = -1, y1 = -1;
      for (int y = 0; y < bmp.Height; y++)
        for (int x = 0; x < bmp.Width; x++)
          if (bmp.GetPixel(x, y).A > 0) {
            if (x < x0) x0 = x; if (y < y0) y0 = y;
            if (x > x1) x1 = x; if (y > y1) y1 = y;
          }
      int w = x1 - x0 + 1, hh = y1 - y0 + 1;
      if (x1 >= 0 && Math.Max(w, hh) * 2 < bmp.Width) {
        int side = Math.Max(w, hh);
        using (Bitmap crop = new Bitmap(side, side))
        using (Graphics g = Graphics.FromImage(crop)) {
          g.DrawImage(bmp, new Rectangle((side - w) / 2, (side - hh) / 2, w, hh), new Rectangle(x0, y0, w, hh), GraphicsUnit.Pixel);
          crop.Save(outPath, ImageFormat.Png);
        }
      } else {
        bmp.Save(outPath, ImageFormat.Png);
      }
    }
    DestroyIcon(h);
  }
}
"@

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition $src

function Get-Key([string]$t) {
  $sha = [System.Security.Cryptography.SHA1]::Create()
  $bytes = $sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($t.ToLower()))
  return (($bytes | ForEach-Object { $_.ToString('x2') }) -join '')
}

function Get-Icon([string]$t) {
  $o = Join-Path $OutDir ((Get-Key $t) + '.png')
  if (-not (Test-Path -LiteralPath $o)) {
    try { [IconX]::Save($t, $o) } catch { return $null }
  }
  if (Test-Path -LiteralPath $o) { return $o }
  return $null
}

if ($Mode -eq 'icon') {
  $p = Get-Icon $Target
  if ($p) { Write-Output $p }
  exit 0
}

if ($Mode -eq 'scan') {
  $items = @{}
  $roots = @(
    (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'),
    (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs')
  )
  foreach ($root in $roots) {
    if (-not (Test-Path -LiteralPath $root)) { continue }
    Get-ChildItem -LiteralPath $root -Recurse -Filter *.lnk -File -ErrorAction SilentlyContinue | ForEach-Object {
      $n = $_.BaseName
      if ($n -match '(?i)uninstall|readme|release notes|license|documentation') { return }
      $k = $n.ToLower()
      if (-not $items.ContainsKey($k)) {
        $items[$k] = [pscustomobject]@{ name = $n; target = $_.FullName }
      }
    }
  }
  try {
    Get-StartApps | Where-Object { $_.AppID -match '!' } | ForEach-Object {
      $k = $_.Name.ToLower()
      if (-not $items.ContainsKey($k)) {
        $items[$k] = [pscustomobject]@{ name = $_.Name; target = ('shell:AppsFolder\' + $_.AppID) }
      }
    }
  } catch { }

  $list = @($items.Values | Sort-Object name)
  $out = foreach ($i in $list) {
    [pscustomobject]@{ name = $i.name; target = $i.target; kind = 'file'; iconPath = (Get-Icon $i.target) }
  }
  if (-not $out) { Write-Output '[]'; exit 0 }
  ConvertTo-Json -InputObject @($out) -Compress
  exit 0
}

param(
  [Parameter(Mandatory = $true)][string]$Path,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Stop'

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
    SHFILEINFO fi = new SHFILEINFO();
    // SHGFI_SYSICONINDEX = 0x4000
    IntPtr r = SHGetFileInfo(path, 0, ref fi, (uint)Marshal.SizeOf(fi), 0x4000);
    if (r != IntPtr.Zero) {
      Guid iid = new Guid("46EB5926-582E-4017-9FDF-E8998DAA0950");
      IImageList list;
      // 4 = SHIL_JUMBO (256x256)
      if (SHGetImageList(4, ref iid, out list) == 0) {
        list.GetIcon(fi.iIcon, 1, ref h); // ILD_TRANSPARENT
      }
    }
    if (h == IntPtr.Zero) {
      // Fallback: standard large icon (SHGFI_ICON = 0x100)
      SHFILEINFO f2 = new SHFILEINFO();
      SHGetFileInfo(path, 0, ref f2, (uint)Marshal.SizeOf(f2), 0x100);
      h = f2.hIcon;
    }
    if (h == IntPtr.Zero) throw new Exception("No icon found");
    using (Icon ic = Icon.FromHandle(h))
    using (Bitmap bmp = ic.ToBitmap()) {
      bmp.Save(outPath, ImageFormat.Png);
    }
    DestroyIcon(h);
  }
}
"@

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition $src
[IconX]::Save($Path, $Out)

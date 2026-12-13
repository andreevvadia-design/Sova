using namespace System.Drawing
using namespace System.Drawing.Drawing2D
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference="Stop"
$stream=[IO.MemoryStream]::new([Convert]::FromBase64String([IO.File]::ReadAllText("$PSScriptRoot/src/icon.txt")))
$owl=[Bitmap]::new($stream)
function New-Surface($w,$h){
 $script:img=[Bitmap]::new($w,$h,[Imaging.PixelFormat]::Format24bppRgb)
 $script:g=[Graphics]::FromImage($img)
 $g.SmoothingMode='AntiAlias'
 $g.InterpolationMode='HighQualityBicubic'
 $g.Clear([ColorTranslator]::FromHtml('#18191e'))
}
function Save-Surface($name){
 $img.Save("$PSScriptRoot/.tools/$name.bmp",[Imaging.ImageFormat]::Bmp)
 $g.Dispose();$img.Dispose()
}
New-Surface 400 720
$path=[GraphicsPath]::new()
$path.AddEllipse(-210,-50,820,820)
$glow=[PathGradientBrush]::new($path)
$glow.CenterColor=[ColorTranslator]::FromHtml('#51497c')
$glow.SurroundColors=@([ColorTranslator]::FromHtml('#18191e'))
$g.FillRectangle($glow,0,0,400,720)
foreach($r in 146,206,274,354){
 $pen=[Pen]::new([Color]::FromArgb(43,199,191,255),2)
 $g.DrawEllipse($pen,200-$r,360-$r,2*$r,2*$r)
 $pen.Dispose()
}
foreach($v in @(@(94,170,11),@(310,540,8),@(66,484,6),@(346,254,6),@(264,100,5))){
 $x,$y,$d=$v
 $brush=[SolidBrush]::new([ColorTranslator]::FromHtml('#d1cbff'))
 $p=[GraphicsPath]::new()
 $p.AddBezier($x,$y-$d,$x,$y,$x,$y,$x+$d,$y)
 $p.AddBezier($x+$d,$y,$x,$y,$x,$y,$x,$y+$d)
 $p.AddBezier($x,$y+$d,$x,$y,$x,$y,$x-$d,$y)
 $p.AddBezier($x-$d,$y,$x,$y,$x,$y,$x,$y-$d)
 $g.FillPath($brush,$p)
}
$g.DrawImage($owl,84,244,232,232)
Save-Surface 'sova-wizard'

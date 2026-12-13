using namespace System.Drawing
using namespace System.Drawing.Drawing2D
Add-Type -AssemblyName System.Drawing
$img=[Bitmap]::new(512,512)
$g=[Graphics]::FromImage($img)
$g.SmoothingMode='AntiAlias'
$g.ScaleTransform(2,2)
function Paint-Oval($x,$y,$w,$h,$a,$b){
$r=[RectangleF]::new($x,$y,$w,$h)
$brush=[LinearGradientBrush]::new($r,[ColorTranslator]::FromHtml("#$a"),[ColorTranslator]::FromHtml("#$b"),75)
$g.FillEllipse($brush,$r)
$brush.Dispose()
}
$p=[GraphicsPath]::new()
$p.AddBezier(12,18,50,22,66,34,76,39)
$p.AddBezier(76,39,110,29,146,29,180,39)
$p.AddBezier(180,39,195,31,220,21,244,18)
$p.AddBezier(244,18,244,48,237,63,235,70)
$p.AddBezier(235,70,286,212,195,240,128,240)
$p.AddBezier(128,240,-1,241,-8,148,21,70)
$p.AddBezier(21,70,16,55,12,35,12,18)
$g.FillPath([LinearGradientBrush]::new([Rectangle]::new(0,0,256,256),[ColorTranslator]::FromHtml('#D2CCFF'),[ColorTranslator]::FromHtml('#6252C4'),68),$p)
foreach($x in 78,178){
Paint-Oval ($x-56) 67 112 116 FFFFFF C4BEF8
Paint-Oval ($x-41) 79 82 88 373352 09091B
Paint-Oval ($x-22) 92 22 22 FFFFFF DCD8FF
Paint-Oval ($x+9) 138 9 9 BAB4FF 7674AF
}
$g.FillPolygon([SolidBrush]::new([ColorTranslator]::FromHtml('#FFC881')),[Point[]]@([Point]::new(111,169),[Point]::new(128,157),[Point]::new(145,169),[Point]::new(128,193)))
$frames=@()
foreach($n in 16,20,24,32,40,48,64,128,256){
$b=[Bitmap]::new($n,$n)
$dc=[Graphics]::FromImage($b)
$dc.InterpolationMode='HighQualityBicubic'
$dc.DrawImage($img,0,0,$n,$n)
$m=[IO.MemoryStream]::new()
$b.Save($m,[Imaging.ImageFormat]::Png)
if($n -eq 128){[IO.File]::WriteAllText("$PWD/src/icon.txt",[Convert]::ToBase64String($m.ToArray()))};$frames+=,@($n,$m.ToArray())
if($n -eq 128){$rgba=[IO.BinaryWriter]::new([IO.File]::Create("$PWD/src/owl.rgba"));for($y=0;$y -lt $n;$y++){for($x=0;$x -lt $n;$x++){$c=$b.GetPixel($x,$y);$rgba.Write($c.R);$rgba.Write($c.G);$rgba.Write($c.B);$rgba.Write($c.A)}};$rgba.Close()}
$dc.Dispose();$b.Dispose()
}
$f=[IO.BinaryWriter]::new([IO.File]::Create("$PWD/sova.ico"))
$f.Write([uint16]0);$f.Write([uint16]1);$f.Write([uint16]$frames.Count)
$off=6+16*$frames.Count
foreach($frame in $frames){$f.Write([byte]($frame[0]%256));$f.Write([byte]($frame[0]%256));$f.Write([uint16]0);$f.Write([uint16]1);$f.Write([uint16]32);$f.Write([int]$frame[1].Length);$f.Write([int]$off);$off+=$frame[1].Length}
foreach($frame in $frames){$f.Write([byte[]]$frame[1])};$f.Close()


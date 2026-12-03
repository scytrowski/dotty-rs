package example
class Target {
  private var calls:Int=0
  def count():Int=calls
  private var firstInt:Int = -2147483648
  private var secondInt:Int = 2147483647
  def firstValueInt():Int=firstInt
  def secondValueInt():Int=secondInt
  def takeInt(a:Int,b:Int):Int={calls=calls+1;firstInt=a;secondInt=b;a}
  private var firstBoolean:Boolean = false
  private var secondBoolean:Boolean = true
  def firstValueBoolean():Boolean=firstBoolean
  def secondValueBoolean():Boolean=secondBoolean
  def takeBoolean(a:Boolean,b:Boolean):Boolean={calls=calls+1;firstBoolean=a;secondBoolean=b;a}
  private var firstLong:Long = -9223372036854775808L
  private var secondLong:Long = 9223372036854775807L
  def firstValueLong():Long=firstLong
  def secondValueLong():Long=secondLong
  def takeLong(a:Long,b:Long):Long={calls=calls+1;firstLong=a;secondLong=b;a}
  private var firstFloat:Float = -0.0f
  private var secondFloat:Float = 1.4e-45f
  def firstValueFloat():Float=firstFloat
  def secondValueFloat():Float=secondFloat
  def takeFloat(a:Float,b:Float):Float={calls=calls+1;firstFloat=a;secondFloat=b;a}
  private var firstDouble:Double = -0.0d
  private var secondDouble:Double = 4.9e-324
  def firstValueDouble():Double=firstDouble
  def secondValueDouble():Double=secondDouble
  def takeDouble(a:Double,b:Double):Double={calls=calls+1;firstDouble=a;secondDouble=b;a}
  def put(a:Int,b:Int):Unit={calls=calls+1;firstInt=a;secondInt=b}
}
class Reader {
  private var key:Int=0
  private var wideKey:Long=0L
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v;wideKey=if (v == -2147483648) -9223372036854775808L else if (v == 2147483647) 9223372036854775807L else if (v == 65536) 4294967296L else if (v == 0) 0L else 4294967297L}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(x:Int,target:Target):Int=target.takeInt((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 2147483647;case 0L | 0L if other => x;case 0L | 4294967296L => -2147483648;case -9223372036854775808L | -9223372036854775808L => 2147483647;case 9223372036854775807L | 9223372036854775807L if flag => -2147483648;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def callBoolean(x:Boolean,target:Target):Boolean=target.takeBoolean((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => true;case 0L | 0L if other => x;case 0L | 4294967296L => false;case -9223372036854775808L | -9223372036854775808L => true;case 9223372036854775807L | 9223372036854775807L if flag => false;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def callLong(x:Long,target:Target):Long=target.takeLong((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 9223372036854775807L;case 0L | 0L if other => x;case 0L | 4294967296L => -9223372036854775808L;case -9223372036854775808L | -9223372036854775808L => 9223372036854775807L;case 9223372036854775807L | 9223372036854775807L if flag => -9223372036854775808L;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def callFloat(x:Float,target:Target):Float=target.takeFloat((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 1.4e-45f;case 0L | 0L if other => x;case 0L | 4294967296L => -0.0f;case -9223372036854775808L | -9223372036854775808L => 1.4e-45f;case 9223372036854775807L | 9223372036854775807L if flag => -0.0f;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def callDouble(x:Double,target:Target):Double=target.takeDouble((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 4.9e-324;case 0L | 0L if other => x;case 0L | 4294967296L => -0.0d;case -9223372036854775808L | -9223372036854775808L => 4.9e-324;case 9223372036854775807L | 9223372036854775807L if flag => -0.0d;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def putInt(x:Int,target:Target):Unit=target.put((wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 2147483647;case 0L | 0L if other => x;case 0L | 4294967296L => -2147483648;case -9223372036854775808L | -9223372036854775808L => 2147483647;case 9223372036854775807L | 9223372036854775807L if flag => -2147483648;case 1L if 1 / zero > 0 => x;case _ => x}),x)
  def trap(x:Int,target:Target):Int=target.takeInt(((if (x == 0) 0L else if (x == 1) 1L else 4294967297L) match {case 0L | 0L if flag => 7;case 0L if 1 / zero > 0 => 8;case 1L => 9;case _ => 11}),0)
}
class Holder(target:Target) {
  private val inner:Target=target
  private var key:Int=0
  private var wideKey:Long=0L
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v;wideKey=if (v == -2147483648) -9223372036854775808L else if (v == 2147483647) 9223372036854775807L else if (v == 65536) 4294967296L else if (v == 0) 0L else 4294967297L}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(noise:Long,unused:Double,x:Int):Int=inner.takeInt(x,(wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 2147483647;case 0L | 0L if other => x;case 0L | 4294967296L => -2147483648;case -9223372036854775808L | -9223372036854775808L => 2147483647;case 9223372036854775807L | 9223372036854775807L if flag => -2147483648;case 1L if 1 / zero > 0 => x;case _ => x}))
  def callBoolean(noise:Long,unused:Double,x:Boolean):Boolean=inner.takeBoolean(x,(wideKey match {case (0L | -9223372036854775808L) | 0L if flag => true;case 0L | 0L if other => x;case 0L | 4294967296L => false;case -9223372036854775808L | -9223372036854775808L => true;case 9223372036854775807L | 9223372036854775807L if flag => false;case 1L if 1 / zero > 0 => x;case _ => x}))
  def callLong(noise:Long,unused:Double,x:Long):Long=inner.takeLong(x,(wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 9223372036854775807L;case 0L | 0L if other => x;case 0L | 4294967296L => -9223372036854775808L;case -9223372036854775808L | -9223372036854775808L => 9223372036854775807L;case 9223372036854775807L | 9223372036854775807L if flag => -9223372036854775808L;case 1L if 1 / zero > 0 => x;case _ => x}))
  def callFloat(noise:Long,unused:Double,x:Float):Float=inner.takeFloat(x,(wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 1.4e-45f;case 0L | 0L if other => x;case 0L | 4294967296L => -0.0f;case -9223372036854775808L | -9223372036854775808L => 1.4e-45f;case 9223372036854775807L | 9223372036854775807L if flag => -0.0f;case 1L if 1 / zero > 0 => x;case _ => x}))
  def callDouble(noise:Long,unused:Double,x:Double):Double=inner.takeDouble(x,(wideKey match {case (0L | -9223372036854775808L) | 0L if flag => 4.9e-324;case 0L | 0L if other => x;case 0L | 4294967296L => -0.0d;case -9223372036854775808L | -9223372036854775808L => 4.9e-324;case 9223372036854775807L | 9223372036854775807L if flag => -0.0d;case 1L if 1 / zero > 0 => x;case _ => x}))
}

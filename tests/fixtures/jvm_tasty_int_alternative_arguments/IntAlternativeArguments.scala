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
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(x:Int,target:Target):Int=target.takeInt((key match {case (0 | -2147483648) | 0 if flag => 2147483647;case 0 | 0 if other => x;case 0 | 65536 => -2147483648;case -2147483648 | -2147483648 => 2147483647;case 2147483647 | 2147483647 if flag => -2147483648;case _ => x}),x)
  def callBoolean(x:Boolean,target:Target):Boolean=target.takeBoolean((key match {case (0 | -2147483648) | 0 if flag => true;case 0 | 0 if other => x;case 0 | 65536 => false;case -2147483648 | -2147483648 => true;case 2147483647 | 2147483647 if flag => false;case _ => x}),x)
  def callLong(x:Long,target:Target):Long=target.takeLong((key match {case (0 | -2147483648) | 0 if flag => 9223372036854775807L;case 0 | 0 if other => x;case 0 | 65536 => -9223372036854775808L;case -2147483648 | -2147483648 => 9223372036854775807L;case 2147483647 | 2147483647 if flag => -9223372036854775808L;case _ => x}),x)
  def callFloat(x:Float,target:Target):Float=target.takeFloat((key match {case (0 | -2147483648) | 0 if flag => 1.4e-45f;case 0 | 0 if other => x;case 0 | 65536 => -0.0f;case -2147483648 | -2147483648 => 1.4e-45f;case 2147483647 | 2147483647 if flag => -0.0f;case _ => x}),x)
  def callDouble(x:Double,target:Target):Double=target.takeDouble((key match {case (0 | -2147483648) | 0 if flag => 4.9e-324;case 0 | 0 if other => x;case 0 | 65536 => -0.0d;case -2147483648 | -2147483648 => 4.9e-324;case 2147483647 | 2147483647 if flag => -0.0d;case _ => x}),x)
  def putInt(x:Int,target:Target):Unit=target.put((key match {case (0 | -2147483648) | 0 if flag => 2147483647;case 0 | 0 if other => x;case 0 | 65536 => -2147483648;case -2147483648 | -2147483648 => 2147483647;case 2147483647 | 2147483647 if flag => -2147483648;case _ => x}),x)
  def trap(x:Int,target:Target):Int=target.takeInt((x match {case 0 | 0 if flag => 7;case 0 | 0 if 1 / zero > 0 => 8;case 1 | 1 => 9;case _ => 11}),0)
}
class Holder(target:Target) {
  private val inner:Target=target
  private var key:Int=0
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(noise:Long,unused:Double,x:Int):Int=inner.takeInt(x,(key match {case (0 | -2147483648) | 0 if flag => 2147483647;case 0 | 0 if other => x;case 0 | 65536 => -2147483648;case -2147483648 | -2147483648 => 2147483647;case 2147483647 | 2147483647 if flag => -2147483648;case _ => x}))
  def callBoolean(noise:Long,unused:Double,x:Boolean):Boolean=inner.takeBoolean(x,(key match {case (0 | -2147483648) | 0 if flag => true;case 0 | 0 if other => x;case 0 | 65536 => false;case -2147483648 | -2147483648 => true;case 2147483647 | 2147483647 if flag => false;case _ => x}))
  def callLong(noise:Long,unused:Double,x:Long):Long=inner.takeLong(x,(key match {case (0 | -2147483648) | 0 if flag => 9223372036854775807L;case 0 | 0 if other => x;case 0 | 65536 => -9223372036854775808L;case -2147483648 | -2147483648 => 9223372036854775807L;case 2147483647 | 2147483647 if flag => -9223372036854775808L;case _ => x}))
  def callFloat(noise:Long,unused:Double,x:Float):Float=inner.takeFloat(x,(key match {case (0 | -2147483648) | 0 if flag => 1.4e-45f;case 0 | 0 if other => x;case 0 | 65536 => -0.0f;case -2147483648 | -2147483648 => 1.4e-45f;case 2147483647 | 2147483647 if flag => -0.0f;case _ => x}))
  def callDouble(noise:Long,unused:Double,x:Double):Double=inner.takeDouble(x,(key match {case (0 | -2147483648) | 0 if flag => 4.9e-324;case 0 | 0 if other => x;case 0 | 65536 => -0.0d;case -2147483648 | -2147483648 => 4.9e-324;case 2147483647 | 2147483647 if flag => -0.0d;case _ => x}))
}

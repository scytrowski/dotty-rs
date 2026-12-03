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
  private var wideKey:Float=0.0f
  private var guard:Boolean=false
  def setGuard(v:Boolean):Unit={guard=v}
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v;wideKey=if (v == -2147483648) -1.0f else if (v == 2147483647) 2.0f else if (v == 65536) 1.5f else if (v == 0) 0.0f else 3.0f}
  def setFloatingKey(v:Float):Unit={wideKey=v}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(x:Int,target:Target):Int=target.takeInt((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => 2147483647;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => -2147483648;case -1.0f | -1.0f => 2147483647;case 2.0f | 2.0f if flag => -2147483648;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def callBoolean(x:Boolean,target:Target):Boolean=target.takeBoolean((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => true;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => false;case -1.0f | -1.0f => true;case 2.0f | 2.0f if flag => false;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def callLong(x:Long,target:Target):Long=target.takeLong((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => 9223372036854775807L;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => -9223372036854775808L;case -1.0f | -1.0f => 9223372036854775807L;case 2.0f | 2.0f if flag => -9223372036854775808L;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def callFloat(x:Float,target:Target):Float=target.takeFloat((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => 1.4e-45f;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => -0.0f;case -1.0f | -1.0f => 1.4e-45f;case 2.0f | 2.0f if flag => -0.0f;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def callDouble(x:Double,target:Target):Double=target.takeDouble((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => 4.9e-324;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => -0.0d;case -1.0f | -1.0f => 4.9e-324;case 2.0f | 2.0f if flag => -0.0d;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def putInt(x:Int,target:Target):Unit=target.put((wideKey match {case _:Float if guard => x;case (0.0f | -1.0f) | -0.0f if flag => 2147483647;case 0.0f | -0.0f if other => x;case 0.0f | 1.5f => -2147483648;case -1.0f | -1.0f => 2147483647;case 2.0f | 2.0f if flag => -2147483648;case 4.0f if 1 / zero > 0 => x;case _:Float => x}),x)
  def trap(x:Int,target:Target):Int=target.takeInt(((if (x == 0) 0.0f else if (x == 1) 1.0f else 3.0f) match {case 0.0f | 0.0f if flag => 7;case 0.0f if 1 / zero > 0 => 8;case 1.0f => 9;case _:Float => 11}),0)
  def identity(x:Float,target:Target):Float=target.takeFloat((x match {case 1.0f if flag => -0.0f;case _:Float => x}),x)
  def soleInt(x:Int,target:Target):Int=target.takeInt((x match {case _:Int => x}),x)
  def soleBoolean(x:Boolean,target:Target):Boolean=target.takeBoolean((x match {case _:Boolean => x}),x)
  def soleLong(x:Long,target:Target):Long=target.takeLong((x match {case _:Long => x}),x)
  def soleFloat(x:Float,target:Target):Float=target.takeFloat((x match {case _:Float => x}),x)
  def soleDouble(x:Double,target:Target):Double=target.takeDouble((x match {case _:Double => x}),x)
  def selectorTrap(x:Int,target:Target):Int=target.takeInt(((1 / x) match {case _:Int => 7}),0)
  def chooseInt(x:Int,target:Target):Int=target.takeInt((x match {case _:Int if flag => 2147483647;case _:Int if other => -2147483648;case _:Int if guard && 1 / zero > 0 => x;case _:Int => x}),x)
  def chooseBoolean(x:Boolean,target:Target):Boolean=target.takeBoolean((x match {case _:Boolean if flag => true;case _:Boolean if other => false;case _:Boolean if guard && 1 / zero > 0 => x;case _:Boolean => x}),x)
  def chooseLong(x:Long,target:Target):Long=target.takeLong((x match {case _:Long if flag => 9223372036854775807L;case _:Long if other => -9223372036854775808L;case _:Long if guard && 1 / zero > 0 => x;case _:Long => x}),x)
  def chooseFloat(x:Float,target:Target):Float=target.takeFloat((x match {case _:Float if flag => 1.4e-45f;case _:Float if other => -0.0f;case _:Float if guard && 1 / zero > 0 => x;case _:Float => x}),x)
  def chooseDouble(x:Double,target:Target):Double=target.takeDouble((x match {case _:Double if flag => 4.9e-324;case _:Double if other => -0.0d;case _:Double if guard && 1 / zero > 0 => x;case _:Double => x}),x)
  def mixed(x:Boolean,target:Target):Int=target.takeInt((x match {case true if flag => 7;case _:Boolean if other => 9;case true => 11;case false => 13}),0)
}
class Holder(target:Target) {
  private val inner:Target=target
  private var key:Int=0
  private var wideKey:Double=0.0d
  private var guard:Boolean=false
  def setGuard(v:Boolean):Unit={guard=v}
  private var flag:Boolean=false
  private var other:Boolean=false
  private val zero:Int=0
  def setKey(v:Int):Unit={key=v;wideKey=if (v == -2147483648) -1.0d else if (v == 2147483647) 2.0d else if (v == 65536) 1.5d else if (v == 0) 0.0d else 3.0d}
  def setFloatingKey(v:Double):Unit={wideKey=v}
  def setFlag(v:Boolean):Unit={flag=v}
  def setOther(v:Boolean):Unit={other=v}
  def callInt(noise:Long,unused:Double,x:Int):Int=inner.takeInt(x,(wideKey match {case _:Double if guard => x;case (0.0d | -1.0d) | -0.0d if flag => 2147483647;case 0.0d | -0.0d if other => x;case 0.0d | 1.5d => -2147483648;case -1.0d | -1.0d => 2147483647;case 2.0d | 2.0d if flag => -2147483648;case 4.0d if 1 / zero > 0 => x;case _:Double => x}))
  def callBoolean(noise:Long,unused:Double,x:Boolean):Boolean=inner.takeBoolean(x,(wideKey match {case _:Double if guard => x;case (0.0d | -1.0d) | -0.0d if flag => true;case 0.0d | -0.0d if other => x;case 0.0d | 1.5d => false;case -1.0d | -1.0d => true;case 2.0d | 2.0d if flag => false;case 4.0d if 1 / zero > 0 => x;case _:Double => x}))
  def callLong(noise:Long,unused:Double,x:Long):Long=inner.takeLong(x,(wideKey match {case _:Double if guard => x;case (0.0d | -1.0d) | -0.0d if flag => 9223372036854775807L;case 0.0d | -0.0d if other => x;case 0.0d | 1.5d => -9223372036854775808L;case -1.0d | -1.0d => 9223372036854775807L;case 2.0d | 2.0d if flag => -9223372036854775808L;case 4.0d if 1 / zero > 0 => x;case _:Double => x}))
  def callFloat(noise:Long,unused:Double,x:Float):Float=inner.takeFloat(x,(wideKey match {case _:Double if guard => x;case (0.0d | -1.0d) | -0.0d if flag => 1.4e-45f;case 0.0d | -0.0d if other => x;case 0.0d | 1.5d => -0.0f;case -1.0d | -1.0d => 1.4e-45f;case 2.0d | 2.0d if flag => -0.0f;case 4.0d if 1 / zero > 0 => x;case _:Double => x}))
  def callDouble(noise:Long,unused:Double,x:Double):Double=inner.takeDouble(x,(wideKey match {case _:Double if guard => x;case (0.0d | -1.0d) | -0.0d if flag => 4.9e-324;case 0.0d | -0.0d if other => x;case 0.0d | 1.5d => -0.0d;case -1.0d | -1.0d => 4.9e-324;case 2.0d | 2.0d if flag => -0.0d;case 4.0d if 1 / zero > 0 => x;case _:Double => x}))
  def identity(x:Double,target:Target):Double=target.takeDouble((x match {case 1.0d if flag => -0.0d;case _:Double => x}),x)
}

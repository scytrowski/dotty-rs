package example
class Target {
  private var calls: Int = 0
  private var wideValue: Long = 0L
  private var tailValue: Double = 0.0d
  def count(): Int = calls
  def wideSeen(): Long = wideValue
  def tailSeen(): Double = tailValue
  private var storedInt: Int = 7
  private var secondStoredInt: Int = 7
  def firstInt(): Int = storedInt
  def secondInt(): Int = secondStoredInt
  def takeInt(a: Int,b: Int): Int = {calls = calls + 1;storedInt = a;secondStoredInt = b;a}
  def wideInt(a: Long,b: Int): Int = {calls = calls + 1;wideValue = a;storedInt = b;b}
  def tailInt(a: Int,b: Double): Int = {calls = calls + 1;storedInt = a;tailValue = b;a}
  def putInt(a: Int,b: Int): Unit = {calls = calls + 1;storedInt = a;secondStoredInt = b}
  private var storedBoolean: Boolean = true
  private var secondStoredBoolean: Boolean = true
  def firstBoolean(): Boolean = storedBoolean
  def secondBoolean(): Boolean = secondStoredBoolean
  def takeBoolean(a: Boolean,b: Boolean): Boolean = {calls = calls + 1;storedBoolean = a;secondStoredBoolean = b;a}
  def wideBoolean(a: Long,b: Boolean): Boolean = {calls = calls + 1;wideValue = a;storedBoolean = b;b}
  def tailBoolean(a: Boolean,b: Double): Boolean = {calls = calls + 1;storedBoolean = a;tailValue = b;a}
  def putBoolean(a: Boolean,b: Boolean): Unit = {calls = calls + 1;storedBoolean = a;secondStoredBoolean = b}
  private var storedLong: Long = 7L
  private var secondStoredLong: Long = 7L
  def firstLong(): Long = storedLong
  def secondLong(): Long = secondStoredLong
  def takeLong(a: Long,b: Long): Long = {calls = calls + 1;storedLong = a;secondStoredLong = b;a}
  def wideLong(a: Long,b: Long): Long = {calls = calls + 1;wideValue = a;storedLong = b;b}
  def tailLong(a: Long,b: Double): Long = {calls = calls + 1;storedLong = a;tailValue = b;a}
  def putLong(a: Long,b: Long): Unit = {calls = calls + 1;storedLong = a;secondStoredLong = b}
  private var storedFloat: Float = 1.25f
  private var secondStoredFloat: Float = 1.25f
  def firstFloat(): Float = storedFloat
  def secondFloat(): Float = secondStoredFloat
  def takeFloat(a: Float,b: Float): Float = {calls = calls + 1;storedFloat = a;secondStoredFloat = b;a}
  def wideFloat(a: Long,b: Float): Float = {calls = calls + 1;wideValue = a;storedFloat = b;b}
  def tailFloat(a: Float,b: Double): Float = {calls = calls + 1;storedFloat = a;tailValue = b;a}
  def putFloat(a: Float,b: Float): Unit = {calls = calls + 1;storedFloat = a;secondStoredFloat = b}
  private var storedDouble: Double = 2.5d
  private var secondStoredDouble: Double = 2.5d
  def firstDouble(): Double = storedDouble
  def secondDouble(): Double = secondStoredDouble
  def takeDouble(a: Double,b: Double): Double = {calls = calls + 1;storedDouble = a;secondStoredDouble = b;a}
  def wideDouble(a: Long,b: Double): Double = {calls = calls + 1;wideValue = a;storedDouble = b;b}
  def tailDouble(a: Double,b: Double): Double = {calls = calls + 1;storedDouble = a;tailValue = b;a}
  def putDouble(a: Double,b: Double): Unit = {calls = calls + 1;storedDouble = a;secondStoredDouble = b}
}
class Reader {
  private val zero: Int = 0
  private var mask: Int = 0
  private var flag: Boolean = true
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v;mask = if (v) 0 else -1}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int,target: Target): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def secondInt(x: Int,target: Target): Int = target.takeInt(((this.seedInt:Int) & (-1:Int):Int),(((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def bothInt(x: Int,y: Int,target: Target): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else y):Int) & (-1:Int):Int),(((if (other) y else this.seedInt):Int) & (-1:Int):Int))
  def nestedInt(x: Int,target: Target): Int = target.takeInt((((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) ((x:Int) & (-1:Int)) else this.seedInt) else ((x:Int) & (-1:Int))):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def literalInt(x: Int,target: Target): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) -2147483648 else 2147483647):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def wideInt(x: Int,target: Target): Int = target.wideInt(4294967297L,(((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def tailInt(x: Int,target: Target): Int = target.tailInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),-0.0d)
  def unitInt(x: Int,target: Target): Unit = target.putInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),(((if (other) this.seedInt else ((x:Int) & (-1:Int))):Int) & (-1:Int):Int))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),this.seedBoolean)
  def secondBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(this.seedBoolean,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean))
  def bothBoolean(x: Boolean,y: Boolean,target: Target): Boolean = target.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedBoolean))
  def nestedBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedBoolean) else x),this.seedBoolean)
  def literalBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) false else true),this.seedBoolean)
  def wideBoolean(x: Boolean,target: Target): Boolean = target.wideBoolean(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean))
  def tailBoolean(x: Boolean,target: Target): Boolean = target.tailBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),-0.0d)
  def unitBoolean(x: Boolean,target: Target): Unit = target.putBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),(if (other) this.seedBoolean else x))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long,target: Target): Long = target.takeLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),this.seedLong)
  def secondLong(x: Long,target: Target): Long = target.takeLong(this.seedLong,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong))
  def bothLong(x: Long,y: Long,target: Target): Long = target.takeLong((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedLong))
  def nestedLong(x: Long,target: Target): Long = target.takeLong((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedLong) else x),this.seedLong)
  def literalLong(x: Long,target: Target): Long = target.takeLong((if ((((mask:Int) & (255:Int)) == 0)) -9223372036854775808L else 9223372036854775807L),this.seedLong)
  def wideLong(x: Long,target: Target): Long = target.wideLong(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong))
  def tailLong(x: Long,target: Target): Long = target.tailLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),-0.0d)
  def unitLong(x: Long,target: Target): Unit = target.putLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),(if (other) this.seedLong else x))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float,target: Target): Float = target.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),this.seedFloat)
  def secondFloat(x: Float,target: Target): Float = target.takeFloat(this.seedFloat,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat))
  def bothFloat(x: Float,y: Float,target: Target): Float = target.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedFloat))
  def nestedFloat(x: Float,target: Target): Float = target.takeFloat((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedFloat) else x),this.seedFloat)
  def literalFloat(x: Float,target: Target): Float = target.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) -0.0f else 1.4e-45f),this.seedFloat)
  def wideFloat(x: Float,target: Target): Float = target.wideFloat(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat))
  def tailFloat(x: Float,target: Target): Float = target.tailFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),-0.0d)
  def unitFloat(x: Float,target: Target): Unit = target.putFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),(if (other) this.seedFloat else x))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double,target: Target): Double = target.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),this.seedDouble)
  def secondDouble(x: Double,target: Target): Double = target.takeDouble(this.seedDouble,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble))
  def bothDouble(x: Double,y: Double,target: Target): Double = target.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedDouble))
  def nestedDouble(x: Double,target: Target): Double = target.takeDouble((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedDouble) else x),this.seedDouble)
  def literalDouble(x: Double,target: Target): Double = target.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) -0.0d else 4.9e-324),this.seedDouble)
  def wideDouble(x: Double,target: Target): Double = target.wideDouble(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble))
  def tailDouble(x: Double,target: Target): Double = target.tailDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),-0.0d)
  def unitDouble(x: Double,target: Target): Unit = target.putDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),(if (other) this.seedDouble else x))
  def arithmeticInt(x: Int,target: Target): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else seedInt) + 1:Int) & (-1:Int):Int),(((if (((x:Int) & (-1:Int)) != 0 && (((mask:Int) & (255:Int)) == 0)) 100 / ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def logicBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(!(if ((((mask:Int) & (255:Int)) == 0)) x else seedBoolean),(if ((((mask:Int) & (255:Int)) == 0)) x else seedBoolean) && other)
  def shadowInt(seedInt: Int,target: Target): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) seedInt else this.seedInt):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def exception0(x: Int,target: Target): Int = target.takeInt((((if (((x:Int) & (-1:Int)) == 0) 7 else 100 / ((x:Int) & (-1:Int))):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception1(x: Int,target: Target): Int = target.takeInt((((if (((x:Int) & (-1:Int)) != 0) 100 / ((x:Int) & (-1:Int)) else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception2(x: Int,target: Target): Int = target.takeInt((((if (((x:Int) & (-1:Int)) == 0) (0 & (100 / ((x:Int) & (-1:Int)))) else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception3(x: Int,target: Target): Int = target.takeInt((((if (((x:Int) & (-1:Int)) != 0) 7 else (0 & (100 / ((x:Int) & (-1:Int))))):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception4(x: Int,target: Target): Int = target.takeInt((((if (true) 7 else 1 / zero):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception5(x: Int,target: Target): Int = target.takeInt((((if (false) 1 / zero else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception6(x: Int,target: Target): Int = target.takeInt((((if (1 / ((x:Int) & (-1:Int)) > 0) 7 else 9):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception7(x: Int,target: Target): Int = target.takeInt((((if (((x:Int) & (-1:Int)) != 0 && 100 / ((x:Int) & (-1:Int)) > 0) 7 else 9):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def middleInt(x: Int,target: Target,y: Int): Int = target.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else y):Int) & (-1:Int):Int),(((if (other) y else this.seedInt):Int) & (-1:Int):Int))
}
class Holder(target: Target) {
  private val zero: Int = 0
  private val inner: Target = target
  private var mask: Int = 0
  private var flag: Boolean = true
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v;mask = if (v) 0 else -1}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int): Int = inner.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def secondInt(x: Int): Int = inner.takeInt(((this.seedInt:Int) & (-1:Int):Int),(((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def bothInt(x: Int,y: Int): Int = inner.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else y):Int) & (-1:Int):Int),(((if (other) y else this.seedInt):Int) & (-1:Int):Int))
  def nestedInt(x: Int): Int = inner.takeInt((((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) ((x:Int) & (-1:Int)) else this.seedInt) else ((x:Int) & (-1:Int))):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def literalInt(x: Int): Int = inner.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) -2147483648 else 2147483647):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def wideInt(x: Int): Int = inner.wideInt(4294967297L,(((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def tailInt(x: Int): Int = inner.tailInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),-0.0d)
  def unitInt(x: Int): Unit = inner.putInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int),(((if (other) this.seedInt else ((x:Int) & (-1:Int))):Int) & (-1:Int):Int))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean): Boolean = inner.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),this.seedBoolean)
  def secondBoolean(x: Boolean): Boolean = inner.takeBoolean(this.seedBoolean,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean))
  def bothBoolean(x: Boolean,y: Boolean): Boolean = inner.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedBoolean))
  def nestedBoolean(x: Boolean): Boolean = inner.takeBoolean((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedBoolean) else x),this.seedBoolean)
  def literalBoolean(x: Boolean): Boolean = inner.takeBoolean((if ((((mask:Int) & (255:Int)) == 0)) false else true),this.seedBoolean)
  def wideBoolean(x: Boolean): Boolean = inner.wideBoolean(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean))
  def tailBoolean(x: Boolean): Boolean = inner.tailBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),-0.0d)
  def unitBoolean(x: Boolean): Unit = inner.putBoolean((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedBoolean),(if (other) this.seedBoolean else x))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long): Long = inner.takeLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),this.seedLong)
  def secondLong(x: Long): Long = inner.takeLong(this.seedLong,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong))
  def bothLong(x: Long,y: Long): Long = inner.takeLong((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedLong))
  def nestedLong(x: Long): Long = inner.takeLong((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedLong) else x),this.seedLong)
  def literalLong(x: Long): Long = inner.takeLong((if ((((mask:Int) & (255:Int)) == 0)) -9223372036854775808L else 9223372036854775807L),this.seedLong)
  def wideLong(x: Long): Long = inner.wideLong(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong))
  def tailLong(x: Long): Long = inner.tailLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),-0.0d)
  def unitLong(x: Long): Unit = inner.putLong((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedLong),(if (other) this.seedLong else x))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float): Float = inner.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),this.seedFloat)
  def secondFloat(x: Float): Float = inner.takeFloat(this.seedFloat,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat))
  def bothFloat(x: Float,y: Float): Float = inner.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedFloat))
  def nestedFloat(x: Float): Float = inner.takeFloat((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedFloat) else x),this.seedFloat)
  def literalFloat(x: Float): Float = inner.takeFloat((if ((((mask:Int) & (255:Int)) == 0)) -0.0f else 1.4e-45f),this.seedFloat)
  def wideFloat(x: Float): Float = inner.wideFloat(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat))
  def tailFloat(x: Float): Float = inner.tailFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),-0.0d)
  def unitFloat(x: Float): Unit = inner.putFloat((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedFloat),(if (other) this.seedFloat else x))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double): Double = inner.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),this.seedDouble)
  def secondDouble(x: Double): Double = inner.takeDouble(this.seedDouble,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble))
  def bothDouble(x: Double,y: Double): Double = inner.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) x else y),(if (other) y else this.seedDouble))
  def nestedDouble(x: Double): Double = inner.takeDouble((if (if ((((mask:Int) & (255:Int)) == 0)) other else !other) (if (other) x else this.seedDouble) else x),this.seedDouble)
  def literalDouble(x: Double): Double = inner.takeDouble((if ((((mask:Int) & (255:Int)) == 0)) -0.0d else 4.9e-324),this.seedDouble)
  def wideDouble(x: Double): Double = inner.wideDouble(4294967297L,(if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble))
  def tailDouble(x: Double): Double = inner.tailDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),-0.0d)
  def unitDouble(x: Double): Unit = inner.putDouble((if ((((mask:Int) & (255:Int)) == 0)) x else this.seedDouble),(if (other) this.seedDouble else x))
  def arithmeticInt(x: Int): Int = inner.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) ((x:Int) & (-1:Int)) else seedInt) + 1:Int) & (-1:Int):Int),(((if (((x:Int) & (-1:Int)) != 0 && (((mask:Int) & (255:Int)) == 0)) 100 / ((x:Int) & (-1:Int)) else this.seedInt):Int) & (-1:Int):Int))
  def logicBoolean(x: Boolean): Boolean = inner.takeBoolean(!(if ((((mask:Int) & (255:Int)) == 0)) x else seedBoolean),(if ((((mask:Int) & (255:Int)) == 0)) x else seedBoolean) && other)
  def shadowInt(seedInt: Int): Int = inner.takeInt((((if ((((mask:Int) & (255:Int)) == 0)) seedInt else this.seedInt):Int) & (-1:Int):Int),((this.seedInt:Int) & (-1:Int):Int))
  def exception0(x: Int): Int = inner.takeInt((((if (((x:Int) & (-1:Int)) == 0) 7 else 100 / ((x:Int) & (-1:Int))):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception1(x: Int): Int = inner.takeInt((((if (((x:Int) & (-1:Int)) != 0) 100 / ((x:Int) & (-1:Int)) else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception2(x: Int): Int = inner.takeInt((((if (((x:Int) & (-1:Int)) == 0) (0 & (100 / ((x:Int) & (-1:Int)))) else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception3(x: Int): Int = inner.takeInt((((if (((x:Int) & (-1:Int)) != 0) 7 else (0 & (100 / ((x:Int) & (-1:Int))))):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception4(x: Int): Int = inner.takeInt((((if (true) 7 else 1 / zero):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception5(x: Int): Int = inner.takeInt((((if (false) 1 / zero else 7):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception6(x: Int): Int = inner.takeInt((((if (1 / ((x:Int) & (-1:Int)) > 0) 7 else 9):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def exception7(x: Int): Int = inner.takeInt((((if (((x:Int) & (-1:Int)) != 0 && 100 / ((x:Int) & (-1:Int)) > 0) 7 else 9):Int) & (-1:Int):Int),((0:Int) & (-1:Int):Int))
  def wideLocalsDouble(noise: Long,unused: Double,x: Double): Double = inner.wideDouble(noise,(if ((((mask:Int) & (255:Int)) == 0)) x else seedDouble))
}

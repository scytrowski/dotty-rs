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
  private var flag: Boolean = true
  private var mode: Int = 65536
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v;mode = if (v) 65536 else 0}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int,target: Target): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),this.seedInt)
  def secondInt(x: Int,target: Target): Int = target.takeInt(this.seedInt,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}))
  def bothInt(x: Int,y: Int,target: Target): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((6:Int) match {case 6 if other => y;case _ => this.seedInt}))
  def nestedInt(x: Int,target: Target): Int = target.takeInt(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((127:Int) match {case 127 if other => x;case _ => this.seedInt});case _ => x}),this.seedInt)
  def literalInt(x: Int,target: Target): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -2147483648;case _ => 2147483647}),this.seedInt)
  def wideInt(x: Int,target: Target): Int = target.wideInt(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}))
  def tailInt(x: Int,target: Target): Int = target.tailInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),-0.0d)
  def unitInt(x: Int,target: Target): Unit = target.putInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),((-32769:Int) match {case -32769 if other => this.seedInt;case _ => x}))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),this.seedBoolean)
  def secondBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(this.seedBoolean,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}))
  def bothBoolean(x: Boolean,y: Boolean,target: Target): Boolean = target.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((2147483647:Int) match {case 2147483647 if other => y;case _ => this.seedBoolean}))
  def nestedBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-1:Int) match {case -1 if other => x;case _ => this.seedBoolean});case _ => x}),this.seedBoolean)
  def literalBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => false;case _ => true}),this.seedBoolean)
  def wideBoolean(x: Boolean,target: Target): Boolean = target.wideBoolean(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}))
  def tailBoolean(x: Boolean,target: Target): Boolean = target.tailBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),-0.0d)
  def unitBoolean(x: Boolean,target: Target): Unit = target.putBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),((-129:Int) match {case -129 if other => this.seedBoolean;case _ => x}))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long,target: Target): Long = target.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),this.seedLong)
  def secondLong(x: Long,target: Target): Long = target.takeLong(this.seedLong,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}))
  def bothLong(x: Long,y: Long,target: Target): Long = target.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((-32769:Int) match {case -32769 if other => y;case _ => this.seedLong}))
  def nestedLong(x: Long,target: Target): Long = target.takeLong(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((65536:Int) match {case 65536 if other => x;case _ => this.seedLong});case _ => x}),this.seedLong)
  def literalLong(x: Long,target: Target): Long = target.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -9223372036854775808L;case _ => 9223372036854775807L}),this.seedLong)
  def wideLong(x: Long,target: Target): Long = target.wideLong(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}))
  def tailLong(x: Long,target: Target): Long = target.tailLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),-0.0d)
  def unitLong(x: Long,target: Target): Unit = target.putLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),((5:Int) match {case 5 if other => this.seedLong;case _ => x}))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float,target: Target): Float = target.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),this.seedFloat)
  def secondFloat(x: Float,target: Target): Float = target.takeFloat(this.seedFloat,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}))
  def bothFloat(x: Float,y: Float,target: Target): Float = target.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((-129:Int) match {case -129 if other => y;case _ => this.seedFloat}))
  def nestedFloat(x: Float,target: Target): Float = target.takeFloat(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-32768:Int) match {case -32768 if other => x;case _ => this.seedFloat});case _ => x}),this.seedFloat)
  def literalFloat(x: Float,target: Target): Float = target.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -0.0f;case _ => 1.4e-45f}),this.seedFloat)
  def wideFloat(x: Float,target: Target): Float = target.wideFloat(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}))
  def tailFloat(x: Float,target: Target): Float = target.tailFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),-0.0d)
  def unitFloat(x: Float,target: Target): Unit = target.putFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),((-2147483648:Int) match {case -2147483648 if other => this.seedFloat;case _ => x}))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double,target: Target): Double = target.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),this.seedDouble)
  def secondDouble(x: Double,target: Target): Double = target.takeDouble(this.seedDouble,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}))
  def bothDouble(x: Double,y: Double,target: Target): Double = target.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((5:Int) match {case 5 if other => y;case _ => this.seedDouble}))
  def nestedDouble(x: Double,target: Target): Double = target.takeDouble(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-128:Int) match {case -128 if other => x;case _ => this.seedDouble});case _ => x}),this.seedDouble)
  def literalDouble(x: Double,target: Target): Double = target.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -0.0d;case _ => 4.9e-324}),this.seedDouble)
  def wideDouble(x: Double,target: Target): Double = target.wideDouble(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}))
  def tailDouble(x: Double,target: Target): Double = target.tailDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),-0.0d)
  def unitDouble(x: Double,target: Target): Unit = target.putDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),((32767:Int) match {case 32767 if other => this.seedDouble;case _ => x}))
  def arithmeticInt(x: Int,target: Target): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedInt}) + 1,((32768:Int) match {case 32768 if x != 0 && flag => 100 / x;case _ => this.seedInt}))
  def logicBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(!(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedBoolean}),(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedBoolean}) && other)
  def shadowInt(seedInt: Int,target: Target): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => seedInt;case _ => this.seedInt}),this.seedInt)
  def exception0(x: Int,target: Target): Int = target.takeInt(((0:Int) match {case 0 if x == 0 => 7;case _ => 100 / x}),0)
  def exception1(x: Int,target: Target): Int = target.takeInt(((-1:Int) match {case -1 if x != 0 => 100 / x;case _ => 7}),0)
  def exception2(x: Int,target: Target): Int = target.takeInt(((5:Int) match {case 5 if x == 0 => 100 / x;case _ => 7}),0)
  def exception3(x: Int,target: Target): Int = target.takeInt(((6:Int) match {case 6 if x != 0 => 7;case _ => 100 / x}),0)
  def exception4(x: Int,target: Target): Int = target.takeInt(((0:Int) match {case 65536 if 1 / zero > 0 => 1 / zero;case _ => 7}),0)
  def exception5(x: Int,target: Target): Int = target.takeInt(((32767:Int) match {case -32769 if 1 / zero > 0 => 1 / zero;case _ => 7}),0)
  def exception6(x: Int,target: Target): Int = target.takeInt(((127:Int) match {case 127 if 1 / x > 0 => 7;case _ => 9}),0)
  def exception7(x: Int,target: Target): Int = target.takeInt(((-129:Int) match {case -129 if x != 0 && 100 / x > 0 => 7;case _ => 9}),0)
  def middleInt(x: Int,target: Target,y: Int): Int = target.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((-32768:Int) match {case -32768 if other => y;case _ => this.seedInt}))
}
class Holder(target: Target) {
  private val zero: Int = 0
  private val inner: Target = target
  private var flag: Boolean = true
  private var mode: Int = 65536
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v;mode = if (v) 65536 else 0}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int): Int = inner.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),this.seedInt)
  def secondInt(x: Int): Int = inner.takeInt(this.seedInt,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}))
  def bothInt(x: Int,y: Int): Int = inner.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((65536:Int) match {case 65536 if other => y;case _ => this.seedInt}))
  def nestedInt(x: Int): Int = inner.takeInt(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((2147483647:Int) match {case 2147483647 if other => x;case _ => this.seedInt});case _ => x}),this.seedInt)
  def literalInt(x: Int): Int = inner.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -2147483648;case _ => 2147483647}),this.seedInt)
  def wideInt(x: Int): Int = inner.wideInt(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}))
  def tailInt(x: Int): Int = inner.tailInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),-0.0d)
  def unitInt(x: Int): Unit = inner.putInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedInt}),((-128:Int) match {case -128 if other => this.seedInt;case _ => x}))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean): Boolean = inner.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),this.seedBoolean)
  def secondBoolean(x: Boolean): Boolean = inner.takeBoolean(this.seedBoolean,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}))
  def bothBoolean(x: Boolean,y: Boolean): Boolean = inner.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((-32768:Int) match {case -32768 if other => y;case _ => this.seedBoolean}))
  def nestedBoolean(x: Boolean): Boolean = inner.takeBoolean(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-32769:Int) match {case -32769 if other => x;case _ => this.seedBoolean});case _ => x}),this.seedBoolean)
  def literalBoolean(x: Boolean): Boolean = inner.takeBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => false;case _ => true}),this.seedBoolean)
  def wideBoolean(x: Boolean): Boolean = inner.wideBoolean(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}))
  def tailBoolean(x: Boolean): Boolean = inner.tailBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),-0.0d)
  def unitBoolean(x: Boolean): Unit = inner.putBoolean((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedBoolean}),((0:Int) match {case 0 if other => this.seedBoolean;case _ => x}))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long): Long = inner.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),this.seedLong)
  def secondLong(x: Long): Long = inner.takeLong(this.seedLong,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}))
  def bothLong(x: Long,y: Long): Long = inner.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((-128:Int) match {case -128 if other => y;case _ => this.seedLong}))
  def nestedLong(x: Long): Long = inner.takeLong(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-129:Int) match {case -129 if other => x;case _ => this.seedLong});case _ => x}),this.seedLong)
  def literalLong(x: Long): Long = inner.takeLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -9223372036854775808L;case _ => 9223372036854775807L}),this.seedLong)
  def wideLong(x: Long): Long = inner.wideLong(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}))
  def tailLong(x: Long): Long = inner.tailLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),-0.0d)
  def unitLong(x: Long): Unit = inner.putLong((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedLong}),((32768:Int) match {case 32768 if other => this.seedLong;case _ => x}))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float): Float = inner.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),this.seedFloat)
  def secondFloat(x: Float): Float = inner.takeFloat(this.seedFloat,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}))
  def bothFloat(x: Float,y: Float): Float = inner.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((0:Int) match {case 0 if other => y;case _ => this.seedFloat}))
  def nestedFloat(x: Float): Float = inner.takeFloat(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((5:Int) match {case 5 if other => x;case _ => this.seedFloat});case _ => x}),this.seedFloat)
  def literalFloat(x: Float): Float = inner.takeFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -0.0f;case _ => 1.4e-45f}),this.seedFloat)
  def wideFloat(x: Float): Float = inner.wideFloat(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}))
  def tailFloat(x: Float): Float = inner.tailFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),-0.0d)
  def unitFloat(x: Float): Unit = inner.putFloat((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedFloat}),((128:Int) match {case 128 if other => this.seedFloat;case _ => x}))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double): Double = inner.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),this.seedDouble)
  def secondDouble(x: Double): Double = inner.takeDouble(this.seedDouble,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}))
  def bothDouble(x: Double,y: Double): Double = inner.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => y}),((32768:Int) match {case 32768 if other => y;case _ => this.seedDouble}))
  def nestedDouble(x: Double): Double = inner.takeDouble(((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => other;case _ => !other}) match {case true if true => ((-2147483648:Int) match {case -2147483648 if other => x;case _ => this.seedDouble});case _ => x}),this.seedDouble)
  def literalDouble(x: Double): Double = inner.takeDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => -0.0d;case _ => 4.9e-324}),this.seedDouble)
  def wideDouble(x: Double): Double = inner.wideDouble(4294967297L,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}))
  def tailDouble(x: Double): Double = inner.tailDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),-0.0d)
  def unitDouble(x: Double): Unit = inner.putDouble((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => this.seedDouble}),((6:Int) match {case 6 if other => this.seedDouble;case _ => x}))
  def arithmeticInt(x: Int): Int = inner.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedInt}) + 1,((127:Int) match {case 127 if x != 0 && flag => 100 / x;case _ => this.seedInt}))
  def logicBoolean(x: Boolean): Boolean = inner.takeBoolean(!(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedBoolean}),(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedBoolean}) && other)
  def shadowInt(seedInt: Int): Int = inner.takeInt((((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => seedInt;case _ => this.seedInt}),this.seedInt)
  def exception0(x: Int): Int = inner.takeInt(((32767:Int) match {case 32767 if x == 0 => 7;case _ => 100 / x}),0)
  def exception1(x: Int): Int = inner.takeInt(((-32769:Int) match {case -32769 if x != 0 => 100 / x;case _ => 7}),0)
  def exception2(x: Int): Int = inner.takeInt(((32768:Int) match {case 32768 if x == 0 => 100 / x;case _ => 7}),0)
  def exception3(x: Int): Int = inner.takeInt(((65536:Int) match {case 65536 if x != 0 => 7;case _ => 100 / x}),0)
  def exception4(x: Int): Int = inner.takeInt(((0:Int) match {case 65536 if 1 / zero > 0 => 1 / zero;case _ => 7}),0)
  def exception5(x: Int): Int = inner.takeInt(((32767:Int) match {case -32769 if 1 / zero > 0 => 1 / zero;case _ => 7}),0)
  def exception6(x: Int): Int = inner.takeInt(((2147483647:Int) match {case 2147483647 if 1 / x > 0 => 7;case _ => 9}),0)
  def exception7(x: Int): Int = inner.takeInt(((0:Int) match {case 0 if x != 0 && 100 / x > 0 => 7;case _ => 9}),0)
  def wideLocalsDouble(noise: Long,unused: Double,x: Double): Double = inner.wideDouble(noise,(((mode:Int) & (-1:Int)) match {case 65536 if (other || !other) => x;case _ => seedDouble}))
}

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
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int,target: Target): Int = target.takeInt((flag match {case true => x;case false => this.seedInt}),this.seedInt)
  def secondInt(x: Int,target: Target): Int = target.takeInt(this.seedInt,(flag match {case true => x;case false => this.seedInt}))
  def bothInt(x: Int,y: Int,target: Target): Int = target.takeInt((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedInt}))
  def nestedInt(x: Int,target: Target): Int = target.takeInt(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedInt;case true => x});case false => x}),this.seedInt)
  def literalInt(x: Int,target: Target): Int = target.takeInt((flag match {case true => -2147483648;case false => 2147483647}),this.seedInt)
  def wideInt(x: Int,target: Target): Int = target.wideInt(4294967297L,(flag match {case true => x;case false => this.seedInt}))
  def tailInt(x: Int,target: Target): Int = target.tailInt((flag match {case true => x;case false => this.seedInt}),-0.0d)
  def unitInt(x: Int,target: Target): Unit = target.putInt((flag match {case true => x;case false => this.seedInt}),(other match {case true => this.seedInt;case false => x}))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((flag match {case true => x;case false => this.seedBoolean}),this.seedBoolean)
  def secondBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(this.seedBoolean,(flag match {case true => x;case false => this.seedBoolean}))
  def bothBoolean(x: Boolean,y: Boolean,target: Target): Boolean = target.takeBoolean((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedBoolean}))
  def nestedBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedBoolean;case true => x});case false => x}),this.seedBoolean)
  def literalBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean((flag match {case true => false;case false => true}),this.seedBoolean)
  def wideBoolean(x: Boolean,target: Target): Boolean = target.wideBoolean(4294967297L,(flag match {case true => x;case false => this.seedBoolean}))
  def tailBoolean(x: Boolean,target: Target): Boolean = target.tailBoolean((flag match {case true => x;case false => this.seedBoolean}),-0.0d)
  def unitBoolean(x: Boolean,target: Target): Unit = target.putBoolean((flag match {case true => x;case false => this.seedBoolean}),(other match {case true => this.seedBoolean;case false => x}))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long,target: Target): Long = target.takeLong((flag match {case true => x;case false => this.seedLong}),this.seedLong)
  def secondLong(x: Long,target: Target): Long = target.takeLong(this.seedLong,(flag match {case true => x;case false => this.seedLong}))
  def bothLong(x: Long,y: Long,target: Target): Long = target.takeLong((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedLong}))
  def nestedLong(x: Long,target: Target): Long = target.takeLong(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedLong;case true => x});case false => x}),this.seedLong)
  def literalLong(x: Long,target: Target): Long = target.takeLong((flag match {case true => -9223372036854775808L;case false => 9223372036854775807L}),this.seedLong)
  def wideLong(x: Long,target: Target): Long = target.wideLong(4294967297L,(flag match {case true => x;case false => this.seedLong}))
  def tailLong(x: Long,target: Target): Long = target.tailLong((flag match {case true => x;case false => this.seedLong}),-0.0d)
  def unitLong(x: Long,target: Target): Unit = target.putLong((flag match {case true => x;case false => this.seedLong}),(other match {case true => this.seedLong;case false => x}))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float,target: Target): Float = target.takeFloat((flag match {case true => x;case false => this.seedFloat}),this.seedFloat)
  def secondFloat(x: Float,target: Target): Float = target.takeFloat(this.seedFloat,(flag match {case true => x;case false => this.seedFloat}))
  def bothFloat(x: Float,y: Float,target: Target): Float = target.takeFloat((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedFloat}))
  def nestedFloat(x: Float,target: Target): Float = target.takeFloat(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedFloat;case true => x});case false => x}),this.seedFloat)
  def literalFloat(x: Float,target: Target): Float = target.takeFloat((flag match {case true => -0.0f;case false => 1.4e-45f}),this.seedFloat)
  def wideFloat(x: Float,target: Target): Float = target.wideFloat(4294967297L,(flag match {case true => x;case false => this.seedFloat}))
  def tailFloat(x: Float,target: Target): Float = target.tailFloat((flag match {case true => x;case false => this.seedFloat}),-0.0d)
  def unitFloat(x: Float,target: Target): Unit = target.putFloat((flag match {case true => x;case false => this.seedFloat}),(other match {case true => this.seedFloat;case false => x}))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double,target: Target): Double = target.takeDouble((flag match {case true => x;case false => this.seedDouble}),this.seedDouble)
  def secondDouble(x: Double,target: Target): Double = target.takeDouble(this.seedDouble,(flag match {case true => x;case false => this.seedDouble}))
  def bothDouble(x: Double,y: Double,target: Target): Double = target.takeDouble((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedDouble}))
  def nestedDouble(x: Double,target: Target): Double = target.takeDouble(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedDouble;case true => x});case false => x}),this.seedDouble)
  def literalDouble(x: Double,target: Target): Double = target.takeDouble((flag match {case true => -0.0d;case false => 4.9e-324}),this.seedDouble)
  def wideDouble(x: Double,target: Target): Double = target.wideDouble(4294967297L,(flag match {case true => x;case false => this.seedDouble}))
  def tailDouble(x: Double,target: Target): Double = target.tailDouble((flag match {case true => x;case false => this.seedDouble}),-0.0d)
  def unitDouble(x: Double,target: Target): Unit = target.putDouble((flag match {case true => x;case false => this.seedDouble}),(other match {case true => this.seedDouble;case false => x}))
  def arithmeticInt(x: Int,target: Target): Int = target.takeInt((flag match {case true => x;case false => seedInt}) + 1,(x != 0 && flag match {case true => 100 / x;case false => this.seedInt}))
  def logicBoolean(x: Boolean,target: Target): Boolean = target.takeBoolean(!(flag match {case true => x;case false => seedBoolean}),(flag match {case true => x;case false => seedBoolean}) && other)
  def shadowInt(seedInt: Int,target: Target): Int = target.takeInt((flag match {case true => seedInt;case false => this.seedInt}),this.seedInt)
  def exception0(x: Int,target: Target): Int = target.takeInt((x == 0 match {case true => 7;case false => 100 / x}),0)
  def exception1(x: Int,target: Target): Int = target.takeInt((x != 0 match {case true => 100 / x;case false => 7}),0)
  def exception2(x: Int,target: Target): Int = target.takeInt((x == 0 match {case true => 100 / x;case false => 7}),0)
  def exception3(x: Int,target: Target): Int = target.takeInt((x != 0 match {case true => 7;case false => 100 / x}),0)
  def exception4(x: Int,target: Target): Int = target.takeInt(((true:Boolean) match {case true => 7;case false => 1 / zero}),0)
  def exception5(x: Int,target: Target): Int = target.takeInt(((false:Boolean) match {case true => 1 / zero;case false => 7}),0)
  def exception6(x: Int,target: Target): Int = target.takeInt((1 / x > 0 match {case true => 7;case false => 9}),0)
  def exception7(x: Int,target: Target): Int = target.takeInt((x != 0 && 100 / x > 0 match {case true => 7;case false => 9}),0)
  def middleInt(x: Int,target: Target,y: Int): Int = target.takeInt((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedInt}))
}
class Holder(target: Target) {
  private val zero: Int = 0
  private val inner: Target = target
  private var flag: Boolean = true
  private var other: Boolean = false
  def setFlag(v: Boolean): Unit = {flag = v}
  def setOther(v: Boolean): Unit = {other = v}
  private var seedInt: Int = 7
  def setInt(v: Int): Unit = {seedInt = v}
  def chooseInt(x: Int): Int = inner.takeInt((flag match {case true => x;case false => this.seedInt}),this.seedInt)
  def secondInt(x: Int): Int = inner.takeInt(this.seedInt,(flag match {case true => x;case false => this.seedInt}))
  def bothInt(x: Int,y: Int): Int = inner.takeInt((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedInt}))
  def nestedInt(x: Int): Int = inner.takeInt(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedInt;case true => x});case false => x}),this.seedInt)
  def literalInt(x: Int): Int = inner.takeInt((flag match {case true => -2147483648;case false => 2147483647}),this.seedInt)
  def wideInt(x: Int): Int = inner.wideInt(4294967297L,(flag match {case true => x;case false => this.seedInt}))
  def tailInt(x: Int): Int = inner.tailInt((flag match {case true => x;case false => this.seedInt}),-0.0d)
  def unitInt(x: Int): Unit = inner.putInt((flag match {case true => x;case false => this.seedInt}),(other match {case true => this.seedInt;case false => x}))
  private var seedBoolean: Boolean = true
  def setBoolean(v: Boolean): Unit = {seedBoolean = v}
  def chooseBoolean(x: Boolean): Boolean = inner.takeBoolean((flag match {case true => x;case false => this.seedBoolean}),this.seedBoolean)
  def secondBoolean(x: Boolean): Boolean = inner.takeBoolean(this.seedBoolean,(flag match {case true => x;case false => this.seedBoolean}))
  def bothBoolean(x: Boolean,y: Boolean): Boolean = inner.takeBoolean((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedBoolean}))
  def nestedBoolean(x: Boolean): Boolean = inner.takeBoolean(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedBoolean;case true => x});case false => x}),this.seedBoolean)
  def literalBoolean(x: Boolean): Boolean = inner.takeBoolean((flag match {case true => false;case false => true}),this.seedBoolean)
  def wideBoolean(x: Boolean): Boolean = inner.wideBoolean(4294967297L,(flag match {case true => x;case false => this.seedBoolean}))
  def tailBoolean(x: Boolean): Boolean = inner.tailBoolean((flag match {case true => x;case false => this.seedBoolean}),-0.0d)
  def unitBoolean(x: Boolean): Unit = inner.putBoolean((flag match {case true => x;case false => this.seedBoolean}),(other match {case true => this.seedBoolean;case false => x}))
  private var seedLong: Long = 7L
  def setLong(v: Long): Unit = {seedLong = v}
  def chooseLong(x: Long): Long = inner.takeLong((flag match {case true => x;case false => this.seedLong}),this.seedLong)
  def secondLong(x: Long): Long = inner.takeLong(this.seedLong,(flag match {case true => x;case false => this.seedLong}))
  def bothLong(x: Long,y: Long): Long = inner.takeLong((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedLong}))
  def nestedLong(x: Long): Long = inner.takeLong(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedLong;case true => x});case false => x}),this.seedLong)
  def literalLong(x: Long): Long = inner.takeLong((flag match {case true => -9223372036854775808L;case false => 9223372036854775807L}),this.seedLong)
  def wideLong(x: Long): Long = inner.wideLong(4294967297L,(flag match {case true => x;case false => this.seedLong}))
  def tailLong(x: Long): Long = inner.tailLong((flag match {case true => x;case false => this.seedLong}),-0.0d)
  def unitLong(x: Long): Unit = inner.putLong((flag match {case true => x;case false => this.seedLong}),(other match {case true => this.seedLong;case false => x}))
  private var seedFloat: Float = 1.25f
  def setFloat(v: Float): Unit = {seedFloat = v}
  def chooseFloat(x: Float): Float = inner.takeFloat((flag match {case true => x;case false => this.seedFloat}),this.seedFloat)
  def secondFloat(x: Float): Float = inner.takeFloat(this.seedFloat,(flag match {case true => x;case false => this.seedFloat}))
  def bothFloat(x: Float,y: Float): Float = inner.takeFloat((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedFloat}))
  def nestedFloat(x: Float): Float = inner.takeFloat(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedFloat;case true => x});case false => x}),this.seedFloat)
  def literalFloat(x: Float): Float = inner.takeFloat((flag match {case true => -0.0f;case false => 1.4e-45f}),this.seedFloat)
  def wideFloat(x: Float): Float = inner.wideFloat(4294967297L,(flag match {case true => x;case false => this.seedFloat}))
  def tailFloat(x: Float): Float = inner.tailFloat((flag match {case true => x;case false => this.seedFloat}),-0.0d)
  def unitFloat(x: Float): Unit = inner.putFloat((flag match {case true => x;case false => this.seedFloat}),(other match {case true => this.seedFloat;case false => x}))
  private var seedDouble: Double = 2.5d
  def setDouble(v: Double): Unit = {seedDouble = v}
  def chooseDouble(x: Double): Double = inner.takeDouble((flag match {case true => x;case false => this.seedDouble}),this.seedDouble)
  def secondDouble(x: Double): Double = inner.takeDouble(this.seedDouble,(flag match {case true => x;case false => this.seedDouble}))
  def bothDouble(x: Double,y: Double): Double = inner.takeDouble((flag match {case true => x;case false => y}),(other match {case true => y;case false => this.seedDouble}))
  def nestedDouble(x: Double): Double = inner.takeDouble(((flag match {case true => other;case false => !other}) match {case true => (other match {case false => this.seedDouble;case true => x});case false => x}),this.seedDouble)
  def literalDouble(x: Double): Double = inner.takeDouble((flag match {case true => -0.0d;case false => 4.9e-324}),this.seedDouble)
  def wideDouble(x: Double): Double = inner.wideDouble(4294967297L,(flag match {case true => x;case false => this.seedDouble}))
  def tailDouble(x: Double): Double = inner.tailDouble((flag match {case true => x;case false => this.seedDouble}),-0.0d)
  def unitDouble(x: Double): Unit = inner.putDouble((flag match {case true => x;case false => this.seedDouble}),(other match {case true => this.seedDouble;case false => x}))
  def arithmeticInt(x: Int): Int = inner.takeInt((flag match {case true => x;case false => seedInt}) + 1,(x != 0 && flag match {case true => 100 / x;case false => this.seedInt}))
  def logicBoolean(x: Boolean): Boolean = inner.takeBoolean(!(flag match {case true => x;case false => seedBoolean}),(flag match {case true => x;case false => seedBoolean}) && other)
  def shadowInt(seedInt: Int): Int = inner.takeInt((flag match {case true => seedInt;case false => this.seedInt}),this.seedInt)
  def exception0(x: Int): Int = inner.takeInt((x == 0 match {case true => 7;case false => 100 / x}),0)
  def exception1(x: Int): Int = inner.takeInt((x != 0 match {case true => 100 / x;case false => 7}),0)
  def exception2(x: Int): Int = inner.takeInt((x == 0 match {case true => 100 / x;case false => 7}),0)
  def exception3(x: Int): Int = inner.takeInt((x != 0 match {case true => 7;case false => 100 / x}),0)
  def exception4(x: Int): Int = inner.takeInt(((true:Boolean) match {case true => 7;case false => 1 / zero}),0)
  def exception5(x: Int): Int = inner.takeInt(((false:Boolean) match {case true => 1 / zero;case false => 7}),0)
  def exception6(x: Int): Int = inner.takeInt((1 / x > 0 match {case true => 7;case false => 9}),0)
  def exception7(x: Int): Int = inner.takeInt((x != 0 && 100 / x > 0 match {case true => 7;case false => 9}),0)
  def wideLocalsDouble(noise: Long,unused: Double,x: Double): Double = inner.wideDouble(noise,(flag match {case true => x;case false => seedDouble}))
}

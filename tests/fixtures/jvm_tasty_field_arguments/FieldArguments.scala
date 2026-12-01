package example
class Target {
  private var calls: Int = 0
  private var first: Int = 0
  private var second: Int = 0
  def count(): Int = calls
  def left(): Int = first
  def right(): Int = second
  def ints(a: Int,b: Int): Int = {calls = calls + 1;first = a;second = b;a - b}
  def mixed(a: Long,b: Int): Int = {calls = calls + 1;wideSeen = a;b}
  def put(a: Int,b: Int): Unit = {calls = calls + 1;first = a;second = b}
  private var flagSeen: Boolean = true
  def flagFirst(): Boolean = flagSeen
  def flags(a: Boolean,b: Boolean): Boolean = {calls = calls + 1;flagSeen = a;b}
  private var wideSeen: Long = 4294967297L
  def wideFirst(): Long = wideSeen
  def wides(a: Long,b: Long): Long = {calls = calls + 1;wideSeen = a;b}
  private var smallSeen: Float = -0.0f
  def smallFirst(): Float = smallSeen
  def smalls(a: Float,b: Float): Float = {calls = calls + 1;smallSeen = a;b}
  private var largeSeen: Double = -0.0d
  def largeFirst(): Double = largeSeen
  def larges(a: Double,b: Double): Double = {calls = calls + 1;largeSeen = a;b}
}
class Reader {
  private val fixed: Int = 19
  private var seed: Int = 7
  def setInt(value: Int): Unit = {this.seed = value}
  private var flag: Boolean = true
  def setBoolean(value: Boolean): Unit = {this.flag = value}
  private var wide: Long = 4294967297L
  def setLong(value: Long): Unit = {this.wide = value}
  private var small: Float = -0.0f
  def setFloat(value: Float): Unit = {this.small = value}
  private var large: Double = -0.0d
  def setDouble(value: Double): Unit = {this.large = value}
  private var other: Int = 3
  def setOther(value: Int): Unit = {other = value}
  def pair(target: Target): Int = target.ints(seed,this.other)
  def immutable(target: Target): Int = target.ints(fixed,this.seed)
  def unit(target: Target): Unit = target.put(this.seed,other)
  def mixed(target: Target): Int = target.mixed(wide,this.seed)
  def add(x: Int,target: Target): Int = target.ints(seed + x,this.other)
  def subtract(x: Int,target: Target): Int = target.ints(this.seed - x,this.other)
  def multiply(x: Int,target: Target): Int = target.ints(seed * x,this.other)
  def divide(x: Int,target: Target): Int = target.ints(this.seed / x,this.other)
  def remainder(x: Int,target: Target): Int = target.ints(seed % x,this.other)
  def nested(x: Int,target: Target): Int = target.ints((seed + x) * (this.other - 2),this.other)
  def readBoolean(target: Target): Boolean = target.flags(flag,this.flag)
  def readLong(target: Target): Long = target.wides(wide,this.wide)
  def readFloat(target: Target): Float = target.smalls(small,this.small)
  def readDouble(target: Target): Double = target.larges(large,this.large)
  def shadow(seed: Int,target: Target): Int = target.ints(seed,this.seed)
}
class Holder(target: Target) {
  private val fixed: Int = 19
  private val inner: Target = target
  private var seed: Int = 7
  def setInt(value: Int): Unit = {this.seed = value}
  private var flag: Boolean = true
  def setBoolean(value: Boolean): Unit = {this.flag = value}
  private var wide: Long = 4294967297L
  def setLong(value: Long): Unit = {this.wide = value}
  private var small: Float = -0.0f
  def setFloat(value: Float): Unit = {this.small = value}
  private var large: Double = -0.0d
  def setDouble(value: Double): Unit = {this.large = value}
  private var other: Int = 3
  def setOther(value: Int): Unit = {other = value}
  def pair(): Int = inner.ints(seed,this.other)
  def immutable(): Int = inner.ints(fixed,this.seed)
  def unit(): Unit = inner.put(this.seed,other)
  def mixed(): Int = inner.mixed(wide,this.seed)
  def add(x: Int): Int = inner.ints(seed + x,this.other)
  def subtract(x: Int): Int = inner.ints(this.seed - x,this.other)
  def multiply(x: Int): Int = inner.ints(seed * x,this.other)
  def divide(x: Int): Int = inner.ints(this.seed / x,this.other)
  def remainder(x: Int): Int = inner.ints(seed % x,this.other)
  def nested(x: Int): Int = inner.ints((seed + x) * (this.other - 2),this.other)
  def readBoolean(): Boolean = inner.flags(flag,this.flag)
  def readLong(): Long = inner.wides(wide,this.wide)
  def readFloat(): Float = inner.smalls(small,this.small)
  def readDouble(): Double = inner.larges(large,this.large)
}

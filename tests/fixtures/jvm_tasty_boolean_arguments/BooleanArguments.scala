package example
class Target {
  private var calls: Int = 0
  private var first: Boolean = false
  private var second: Boolean = false
  private var longSeen: Long = 0L
  private var doubleSeen: Double = 0.0d
  def count(): Int = calls
  def left(): Boolean = first
  def right(): Boolean = second
  def wideSeen(): Long = longSeen
  def tailSeen(): Double = doubleSeen
  def store(a: Boolean,b: Boolean): Boolean = {calls = calls + 1;first = a;second = b;a ^ b}
  def wide(a: Long,b: Boolean): Boolean = {calls = calls + 1;longSeen = a;first = b;b}
  def tail(a: Boolean,b: Double): Boolean = {calls = calls + 1;first = a;doubleSeen = b;a}
  def put(a: Boolean,b: Boolean): Unit = {calls = calls + 1;first = a;second = b}
  def asInt(a: Boolean): Int = {calls = calls + 1;first = a;7}
  def asLong(a: Boolean): Long = {calls = calls + 1;first = a;4294967297L}
  def asFloat(a: Boolean): Float = {calls = calls + 1;first = a;-0.0f}
  def asDouble(a: Boolean): Double = {calls = calls + 1;first = a;-0.0d}
}
class Reader {
  private val fixed: Boolean = false
  private var flag: Boolean = true
  private var other: Boolean = false
  private val longValue: Long = 4294967297L
  private val doubleValue: Double = -0.0d
  def setFlag(value: Boolean): Unit = {flag = value}
  def setOther(value: Boolean): Unit = {other = value}
  def not(a: Boolean,target: Target): Boolean = target.store(!a,this.other)
  def doubleNot(a: Boolean,target: Target): Boolean = target.store(!(!a),this.other)
  def and(a: Boolean,target: Target): Boolean = target.store(a & flag,this.other)
  def or(a: Boolean,target: Target): Boolean = target.store(a | this.flag,this.other)
  def xor(a: Boolean,target: Target): Boolean = target.store(a ^ flag,this.other)
  def notAnd(a: Boolean,target: Target): Boolean = target.store(!(a & this.flag),this.other)
  def nested(a: Boolean,target: Target): Boolean = target.store((!a | flag) ^ (a & !this.flag),this.other)
  def andTrue(a: Boolean,target: Target): Boolean = target.store(a & true,this.other)
  def falseOr(a: Boolean,target: Target): Boolean = target.store(false | a,this.other)
  def notField(a: Boolean,target: Target): Boolean = target.store(!this.flag,this.other)
  def second(a: Boolean,target: Target): Boolean = target.store(flag,!a)
  def wide(a: Boolean,target: Target): Boolean = target.wide(longValue,!(a & this.flag))
  def tail(a: Boolean,target: Target): Boolean = target.tail(!a,doubleValue)
  def unit(a: Boolean,target: Target): Unit = target.put(!a,a | flag)
  def resultInt(a: Boolean,target: Target): Int = target.asInt(!a)
  def resultLong(a: Boolean,target: Target): Long = target.asLong(!a)
  def resultFloat(a: Boolean,target: Target): Float = target.asFloat(!a)
  def resultDouble(a: Boolean,target: Target): Double = target.asDouble(!a)
  def both(a: Boolean,b: Boolean,target: Target): Boolean = target.store(!a,b ^ flag)
  def middle(a: Boolean,target: Target,b: Boolean): Boolean = target.store(!a,b ^ flag)
  def shadow(flag: Boolean,target: Target): Boolean = target.store(!flag,!this.flag)
  def fields(target: Target): Boolean = target.store(!this.flag,!fixed)
}
class Holder(target: Target) {
  private val fixed: Boolean = false
  private val inner: Target = target
  private var flag: Boolean = true
  private var other: Boolean = false
  private val longValue: Long = 4294967297L
  private val doubleValue: Double = -0.0d
  def setFlag(value: Boolean): Unit = {flag = value}
  def setOther(value: Boolean): Unit = {other = value}
  def not(a: Boolean): Boolean = inner.store(!a,this.other)
  def doubleNot(a: Boolean): Boolean = inner.store(!(!a),this.other)
  def and(a: Boolean): Boolean = inner.store(a & flag,this.other)
  def or(a: Boolean): Boolean = inner.store(a | this.flag,this.other)
  def xor(a: Boolean): Boolean = inner.store(a ^ flag,this.other)
  def notAnd(a: Boolean): Boolean = inner.store(!(a & this.flag),this.other)
  def nested(a: Boolean): Boolean = inner.store((!a | flag) ^ (a & !this.flag),this.other)
  def andTrue(a: Boolean): Boolean = inner.store(a & true,this.other)
  def falseOr(a: Boolean): Boolean = inner.store(false | a,this.other)
  def notField(a: Boolean): Boolean = inner.store(!this.flag,this.other)
  def second(a: Boolean): Boolean = inner.store(flag,!a)
  def wide(a: Boolean): Boolean = inner.wide(longValue,!(a & this.flag))
  def tail(a: Boolean): Boolean = inner.tail(!a,doubleValue)
  def unit(a: Boolean): Unit = inner.put(!a,a | flag)
  def resultInt(a: Boolean): Int = inner.asInt(!a)
  def resultLong(a: Boolean): Long = inner.asLong(!a)
  def resultFloat(a: Boolean): Float = inner.asFloat(!a)
  def resultDouble(a: Boolean): Double = inner.asDouble(!a)
  def both(a: Boolean,b: Boolean): Boolean = inner.store(!a,b ^ flag)
  def shadow(flag: Boolean): Boolean = inner.store(!flag,!this.flag)
  def fields(): Boolean = inner.store(!this.flag,!fixed)
}

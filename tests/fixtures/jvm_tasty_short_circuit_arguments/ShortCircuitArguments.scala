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
  private val fixed: Int = 0
  private var seed: Int = 7
  private var flag: Boolean = true
  private var other: Boolean = false
  private val zero: Int = 0
  def setSeed(value: Int): Unit = {seed = value}
  def setFlag(value: Boolean): Unit = {flag = value}
  def setOther(value: Boolean): Unit = {other = value}
  def guardAnd(x: Int,target: Target): Boolean = target.store(x != 0 && 100 / x > seed,this.other)
  def guardOr(x: Int,target: Target): Boolean = target.store(x == 0 || 100 / x > this.seed,this.other)
  def nestedOr(x: Int,target: Target): Boolean = target.store((x != 0 && 100 / x > seed) || x == seed,this.other)
  def nestedAnd(x: Int,target: Target): Boolean = target.store((x == 0 || 100 / x > seed) && x <= seed,this.other)
  def xor(x: Int,target: Target): Boolean = target.store((x != 0 && 100 / x > seed) ^ (x == seed),this.other)
  def not(x: Int,target: Target): Boolean = target.store(!(x == 0 || 100 / x > seed),this.other)
  def eq(x: Int,target: Target): Boolean = target.store((x == 0 || 100 / x > seed) == (x < seed),this.other)
  def overflow(x: Int,target: Target): Boolean = target.store((x + 1 > seed) && (x < this.seed),this.other)
  def and(a: Boolean,target: Target): Boolean = target.store(a && flag,this.other)
  def or(a: Boolean,target: Target): Boolean = target.store(a || flag,this.other)
  def notAnd(a: Boolean,target: Target): Boolean = target.store(!a && this.flag,this.other)
  def equalChain(a: Boolean,target: Target): Boolean = target.store((a && flag) || (!a && !this.flag),this.other)
  def diffChain(a: Boolean,target: Target): Boolean = target.store((a || flag) && (!a || !this.flag),this.other)
  def xorChain(a: Boolean,target: Target): Boolean = target.store((a && flag) ^ (a || this.flag),this.other)
  def notChain(a: Boolean,target: Target): Boolean = target.store(!(a && !this.flag),this.other)
  def eqChain(a: Boolean,target: Target): Boolean = target.store((a || flag) == (a && this.flag),this.other)
  def second(x: Int,target: Target): Boolean = target.store(flag,x != 0 && 100 / x > seed)
  def wide(x: Int,target: Target): Boolean = target.wide(4294967297L,x == 0 || 100 / x > seed)
  def tail(x: Int,target: Target): Boolean = target.tail(x != 0 && 100 / x > seed,-0.0d)
  def unit(x: Int,target: Target): Unit = target.put(x != 0 && 100 / x > seed,x == 0 || 100 / x > seed)
  def resultInt(x: Int,target: Target): Int = target.asInt(x != 0 && 100 / x > seed)
  def resultLong(x: Int,target: Target): Long = target.asLong(x != 0 && 100 / x > seed)
  def resultFloat(x: Int,target: Target): Float = target.asFloat(x != 0 && 100 / x > seed)
  def resultDouble(x: Int,target: Target): Double = target.asDouble(x != 0 && 100 / x > seed)
  def both(x: Int,y: Int,target: Target): Boolean = target.store(x != 0 && 100 / x > y,y == 0 || 100 / y > seed)
  def mixed(x: Int,a: Boolean,target: Target): Boolean = target.store(x != 0 && 100 / x > seed,a || flag)
  def shadow(seed: Int,target: Target): Boolean = target.store(seed != 0 && 100 / seed > this.seed,seed == 0 || seed == this.seed)
  def fields(target: Target): Boolean = target.store(fixed == 0 || 1 / zero > 0,flag && this.other)
  def exception(x: Int,target: Target): Boolean = target.store(x == 0 && 100 / x > seed,this.other)
  def exceptionsFirst(x: Int,target: Target): Boolean = target.store(true && 100 / x > seed,true || 1 / zero > 0)
  def exceptionsSecond(x: Int,target: Target): Boolean = target.store(false && 100 / x > seed,false || 100 / x > seed)
  def skipBoth(x: Int,target: Target): Boolean = target.store(false && 1 / zero > 0,true || 100 / x > seed)
  def eagerAnd(x: Int,target: Target): Boolean = target.store(false & (100 / x > seed),this.other)
  def eagerOr(x: Int,target: Target): Boolean = target.store(true | (100 / x > seed),this.other)
  def leftThrows(x: Int,target: Target): Boolean = target.store((100 / x > seed) && false,this.other)
  def middle(x: Int,target: Target,y: Int): Boolean = target.store(x != 0 && 100 / x > y,y == 0 || 100 / y > seed)
}
class Holder(target: Target) {
  private val fixed: Int = 0
  private val inner: Target = target
  private var seed: Int = 7
  private var flag: Boolean = true
  private var other: Boolean = false
  private val zero: Int = 0
  def setSeed(value: Int): Unit = {seed = value}
  def setFlag(value: Boolean): Unit = {flag = value}
  def setOther(value: Boolean): Unit = {other = value}
  def guardAnd(x: Int): Boolean = inner.store(x != 0 && 100 / x > seed,this.other)
  def guardOr(x: Int): Boolean = inner.store(x == 0 || 100 / x > this.seed,this.other)
  def nestedOr(x: Int): Boolean = inner.store((x != 0 && 100 / x > seed) || x == seed,this.other)
  def nestedAnd(x: Int): Boolean = inner.store((x == 0 || 100 / x > seed) && x <= seed,this.other)
  def xor(x: Int): Boolean = inner.store((x != 0 && 100 / x > seed) ^ (x == seed),this.other)
  def not(x: Int): Boolean = inner.store(!(x == 0 || 100 / x > seed),this.other)
  def eq(x: Int): Boolean = inner.store((x == 0 || 100 / x > seed) == (x < seed),this.other)
  def overflow(x: Int): Boolean = inner.store((x + 1 > seed) && (x < this.seed),this.other)
  def and(a: Boolean): Boolean = inner.store(a && flag,this.other)
  def or(a: Boolean): Boolean = inner.store(a || flag,this.other)
  def notAnd(a: Boolean): Boolean = inner.store(!a && this.flag,this.other)
  def equalChain(a: Boolean): Boolean = inner.store((a && flag) || (!a && !this.flag),this.other)
  def diffChain(a: Boolean): Boolean = inner.store((a || flag) && (!a || !this.flag),this.other)
  def xorChain(a: Boolean): Boolean = inner.store((a && flag) ^ (a || this.flag),this.other)
  def notChain(a: Boolean): Boolean = inner.store(!(a && !this.flag),this.other)
  def eqChain(a: Boolean): Boolean = inner.store((a || flag) == (a && this.flag),this.other)
  def second(x: Int): Boolean = inner.store(flag,x != 0 && 100 / x > seed)
  def wide(x: Int): Boolean = inner.wide(4294967297L,x == 0 || 100 / x > seed)
  def tail(x: Int): Boolean = inner.tail(x != 0 && 100 / x > seed,-0.0d)
  def unit(x: Int): Unit = inner.put(x != 0 && 100 / x > seed,x == 0 || 100 / x > seed)
  def resultInt(x: Int): Int = inner.asInt(x != 0 && 100 / x > seed)
  def resultLong(x: Int): Long = inner.asLong(x != 0 && 100 / x > seed)
  def resultFloat(x: Int): Float = inner.asFloat(x != 0 && 100 / x > seed)
  def resultDouble(x: Int): Double = inner.asDouble(x != 0 && 100 / x > seed)
  def both(x: Int,y: Int): Boolean = inner.store(x != 0 && 100 / x > y,y == 0 || 100 / y > seed)
  def mixed(x: Int,a: Boolean): Boolean = inner.store(x != 0 && 100 / x > seed,a || flag)
  def shadow(seed: Int): Boolean = inner.store(seed != 0 && 100 / seed > this.seed,seed == 0 || seed == this.seed)
  def fields(): Boolean = inner.store(fixed == 0 || 1 / zero > 0,flag && this.other)
  def exception(x: Int): Boolean = inner.store(x == 0 && 100 / x > seed,this.other)
  def exceptionsFirst(x: Int): Boolean = inner.store(true && 100 / x > seed,true || 1 / zero > 0)
  def exceptionsSecond(x: Int): Boolean = inner.store(false && 100 / x > seed,false || 100 / x > seed)
  def skipBoth(x: Int): Boolean = inner.store(false && 1 / zero > 0,true || 100 / x > seed)
  def eagerAnd(x: Int): Boolean = inner.store(false & (100 / x > seed),this.other)
  def eagerOr(x: Int): Boolean = inner.store(true | (100 / x > seed),this.other)
  def leftThrows(x: Int): Boolean = inner.store((100 / x > seed) && false,this.other)
  def wideLocals(noise: Long,unused: Double,x: Int): Boolean = inner.wide(noise,x != 0 && 100 / x > seed)
}

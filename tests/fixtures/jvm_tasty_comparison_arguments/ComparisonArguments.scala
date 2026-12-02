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
  def lt(x: Int,target: Target): Boolean = target.store(x < seed,this.other)
  def le(x: Int,target: Target): Boolean = target.store(x <= this.seed,this.other)
  def gt(x: Int,target: Target): Boolean = target.store(x > seed,this.other)
  def ge(x: Int,target: Target): Boolean = target.store(x >= seed,this.other)
  def eq(x: Int,target: Target): Boolean = target.store(x == seed,this.other)
  def ne(x: Int,target: Target): Boolean = target.store(x != seed,this.other)
  def overflow(x: Int,target: Target): Boolean = target.store((x + 1) > this.seed,this.other)
  def nested(x: Int,target: Target): Boolean = target.store((x < seed) ^ (x == seed),this.other)
  def divide(x: Int,target: Target): Boolean = target.store((x / 2) <= (this.seed % 3),this.other)
  def compare(x: Int,target: Target): Boolean = target.store((x < seed) == (x >= seed),this.other)
  def boolEq(a: Boolean,target: Target): Boolean = target.store(a == flag,this.other)
  def boolNe(a: Boolean,target: Target): Boolean = target.store(a != this.flag,this.other)
  def boolNested(a: Boolean,target: Target): Boolean = target.store((!a | flag) == (a & !this.flag),this.other)
  def second(x: Int,target: Target): Boolean = target.store(flag,x < seed)
  def wide(x: Int,target: Target): Boolean = target.wide(4294967297L,(x + 1) >= seed)
  def tail(x: Int,target: Target): Boolean = target.tail(x != seed,-0.0d)
  def unit(x: Int,target: Target): Unit = target.put(x < seed,x >= seed)
  def resultInt(x: Int,target: Target): Int = target.asInt(x == seed)
  def resultLong(x: Int,target: Target): Long = target.asLong(x == seed)
  def resultFloat(x: Int,target: Target): Float = target.asFloat(x == seed)
  def resultDouble(x: Int,target: Target): Double = target.asDouble(x == seed)
  def both(x: Int,y: Int,target: Target): Boolean = target.store(x < y,x == seed)
  def mixed(x: Int,a: Boolean,target: Target): Boolean = target.store(x > seed,a != flag)
  def shadow(seed: Int,target: Target): Boolean = target.store(seed == this.seed,seed < this.seed)
  def fields(target: Target): Boolean = target.store(fixed < seed,flag == this.other)
  def exception(x: Int,target: Target): Boolean = target.store((100 / x) > seed,x < seed)
  def exceptionsFirst(x: Int,target: Target): Boolean = target.store((100 / x) > seed,(1 / this.zero) == 1)
  def exceptionsSecond(x: Int,target: Target): Boolean = target.store(x < seed,(100 / x) > seed)
  def middle(x: Int,target: Target,y: Int): Boolean = target.store(x < y,x == seed)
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
  def lt(x: Int): Boolean = inner.store(x < seed,this.other)
  def le(x: Int): Boolean = inner.store(x <= this.seed,this.other)
  def gt(x: Int): Boolean = inner.store(x > seed,this.other)
  def ge(x: Int): Boolean = inner.store(x >= seed,this.other)
  def eq(x: Int): Boolean = inner.store(x == seed,this.other)
  def ne(x: Int): Boolean = inner.store(x != seed,this.other)
  def overflow(x: Int): Boolean = inner.store((x + 1) > this.seed,this.other)
  def nested(x: Int): Boolean = inner.store((x < seed) ^ (x == seed),this.other)
  def divide(x: Int): Boolean = inner.store((x / 2) <= (this.seed % 3),this.other)
  def compare(x: Int): Boolean = inner.store((x < seed) == (x >= seed),this.other)
  def boolEq(a: Boolean): Boolean = inner.store(a == flag,this.other)
  def boolNe(a: Boolean): Boolean = inner.store(a != this.flag,this.other)
  def boolNested(a: Boolean): Boolean = inner.store((!a | flag) == (a & !this.flag),this.other)
  def second(x: Int): Boolean = inner.store(flag,x < seed)
  def wide(x: Int): Boolean = inner.wide(4294967297L,(x + 1) >= seed)
  def tail(x: Int): Boolean = inner.tail(x != seed,-0.0d)
  def unit(x: Int): Unit = inner.put(x < seed,x >= seed)
  def resultInt(x: Int): Int = inner.asInt(x == seed)
  def resultLong(x: Int): Long = inner.asLong(x == seed)
  def resultFloat(x: Int): Float = inner.asFloat(x == seed)
  def resultDouble(x: Int): Double = inner.asDouble(x == seed)
  def both(x: Int,y: Int): Boolean = inner.store(x < y,x == seed)
  def mixed(x: Int,a: Boolean): Boolean = inner.store(x > seed,a != flag)
  def shadow(seed: Int): Boolean = inner.store(seed == this.seed,seed < this.seed)
  def fields(): Boolean = inner.store(fixed < seed,flag == this.other)
  def exception(x: Int): Boolean = inner.store((100 / x) > seed,x < seed)
  def exceptionsFirst(x: Int): Boolean = inner.store((100 / x) > seed,(1 / this.zero) == 1)
  def exceptionsSecond(x: Int): Boolean = inner.store(x < seed,(100 / x) > seed)
}

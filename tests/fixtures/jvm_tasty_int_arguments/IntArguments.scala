package example
class Target {
private var calls: Int = 0
private var first: Int = 0
private var second: Int = 0
private var wide: Long = 0L
private var fraction: Double = 0.0d
def observed(): Int = calls
def left(): Int = first
def right(): Int = second
def longValue(): Long = wide
def doubleValue(): Double = fraction
def unary(x: Int): Int = {calls = calls + 1;first = x;x}
def pair(left: Int,right: Int): Int = {calls = calls + 1;first = left;second = right;right}
def longPair(left: Long,right: Int): Long = {calls = calls + 1;wide = left;second = right;left}
def doublePair(left: Int,right: Double): Double = {calls = calls + 1;first = left;fraction = right;right}
def resultZ(x: Int): Boolean = {calls = calls + 1;first = x;true}
def resultL(x: Int): Long = {calls = calls + 1;first = x;4294967297L}
def resultF(x: Int): Float = {calls = calls + 1;first = x;-0.0f}
def resultD(x: Int): Double = {calls = calls + 1;first = x;4.9e-324}
def resultV(x: Int): Unit = {calls = calls + 1;first = x;()}
}
class Holder(target: Target) {
private val inner: Target = target
def add(x: Int): Int = inner.unary(x + 3)
def sub(x: Int): Int = inner.unary(x - 3)
def mul(x: Int): Int = inner.unary(x * 3)
def div(x: Int): Int = inner.unary(x / 3)
def rem(x: Int): Int = inner.unary(x % 3)
def nested(x: Int): Int = inner.pair((x + 3) * (x - 2),x / 3)
def both(x: Int): Int = inner.pair(x / 3,x % 3)
def ordered(x: Int,y: Int): Int = inner.pair(x - y,y - x)
def divideMinusOne(x: Int): Int = inner.unary(x / -1)
def remainderMinusOne(x: Int): Int = inner.unary(x % -1)
def divideZero(x: Int): Int = inner.unary(x / 0)
def remainderZero(x: Int): Int = inner.unary(x % 0)
def mixedLong(x: Int): Long = inner.longPair(-9223372036854775808L,(x + 3) * (x - 2))
def mixedDouble(x: Int): Double = inner.doublePair((x + 3) * (x - 2),-0.0d)
def resultZ(x: Int): Boolean = inner.resultZ(x + 1)
def resultL(x: Int): Long = inner.resultL(x + 1)
def resultF(x: Int): Float = inner.resultF(x + 1)
def resultD(x: Int): Double = inner.resultD(x + 1)
def resultV(x: Int): Unit = inner.resultV(x + 1)
def wideSlots(noiseLong: Long,noiseDouble: Double,x: Int): Int = inner.unary(x + 3)
}
class Reader {
def add(x: Int,target: Target): Int = target.unary(x + 3)
def sub(x: Int,target: Target): Int = target.unary(x - 3)
def mul(x: Int,target: Target): Int = target.unary(x * 3)
def div(x: Int,target: Target): Int = target.unary(x / 3)
def rem(x: Int,target: Target): Int = target.unary(x % 3)
def nested(x: Int,target: Target): Int = target.pair((x + 3) * (x - 2),x / 3)
def both(x: Int,target: Target): Int = target.pair(x / 3,x % 3)
def ordered(x: Int,y: Int,target: Target): Int = target.pair(x - y,y - x)
def divideMinusOne(x: Int,target: Target): Int = target.unary(x / -1)
def remainderMinusOne(x: Int,target: Target): Int = target.unary(x % -1)
def divideZero(x: Int,target: Target): Int = target.unary(x / 0)
def remainderZero(x: Int,target: Target): Int = target.unary(x % 0)
def mixedLong(x: Int,target: Target): Long = target.longPair(-9223372036854775808L,(x + 3) * (x - 2))
def mixedDouble(x: Int,target: Target): Double = target.doublePair((x + 3) * (x - 2),-0.0d)
def resultZ(x: Int,target: Target): Boolean = target.resultZ(x + 1)
def resultL(x: Int,target: Target): Long = target.resultL(x + 1)
def resultF(x: Int,target: Target): Float = target.resultF(x + 1)
def resultD(x: Int,target: Target): Double = target.resultD(x + 1)
def resultV(x: Int,target: Target): Unit = target.resultV(x + 1)
}

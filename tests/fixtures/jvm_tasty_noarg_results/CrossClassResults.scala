package example

class TargetI(seed: Int) {
 private val initial: Int = seed
 private var current: Int = seed
 private var hits: Int = 0
 def get(): Int = {hits = hits + 1;current}
 def reset(): Unit = {current = initial;hits = hits + 1;()}
 def set(value: Int): Unit = current = value
 def observed(): Int = hits
}
class HolderI(target: TargetI) {
 private val inner: TargetI = target
 def read(): Int = inner.get()
 def reset(): Unit = inner.reset()
 def observed(): Int = inner.observed()
}
class TargetB(seed: Boolean) {
 private val initial: Boolean = seed
 private var current: Boolean = seed
 private var hits: Int = 0
 def get(): Boolean = {hits = hits + 1;current}
 def reset(): Unit = {current = initial;hits = hits + 1;()}
 def set(value: Boolean): Unit = current = value
 def observed(): Int = hits
}
class HolderB(target: TargetB) {
 private val inner: TargetB = target
 def read(): Boolean = inner.get()
 def reset(): Unit = inner.reset()
 def observed(): Int = inner.observed()
}
class TargetL(seed: Long) {
 private val initial: Long = seed
 private var current: Long = seed
 private var hits: Int = 0
 def get(): Long = {hits = hits + 1;current}
 def reset(): Unit = {current = initial;hits = hits + 1;()}
 def set(value: Long): Unit = current = value
 def observed(): Int = hits
}
class HolderL(target: TargetL) {
 private val inner: TargetL = target
 def read(): Long = inner.get()
 def reset(): Unit = inner.reset()
 def observed(): Int = inner.observed()
}
class TargetF(seed: Float) {
 private val initial: Float = seed
 private var current: Float = seed
 private var hits: Int = 0
 def get(): Float = {hits = hits + 1;current}
 def reset(): Unit = {current = initial;hits = hits + 1;()}
 def set(value: Float): Unit = current = value
 def observed(): Int = hits
}
class HolderF(target: TargetF) {
 private val inner: TargetF = target
 def read(): Float = inner.get()
 def reset(): Unit = inner.reset()
 def observed(): Int = inner.observed()
}
class TargetD(seed: Double) {
 private val initial: Double = seed
 private var current: Double = seed
 private var hits: Int = 0
 def get(): Double = {hits = hits + 1;current}
 def reset(): Unit = {current = initial;hits = hits + 1;()}
 def set(value: Double): Unit = current = value
 def observed(): Int = hits
}
class HolderD(target: TargetD) {
 private val inner: TargetD = target
 def read(): Double = inner.get()
 def reset(): Unit = inner.reset()
 def observed(): Int = inner.observed()
}
class Reader {
 def readI(target: TargetI): Int = target.get()
 def resetI(target: TargetI): Unit = target.reset()
 def observedI(target: TargetI): Int = target.observed()
 def readB(target: TargetB): Boolean = target.get()
 def resetB(target: TargetB): Unit = target.reset()
 def observedB(target: TargetB): Int = target.observed()
 def readL(target: TargetL): Long = target.get()
 def resetL(target: TargetL): Unit = target.reset()
 def observedL(target: TargetL): Int = target.observed()
 def readF(target: TargetF): Float = target.get()
 def resetF(target: TargetF): Unit = target.reset()
 def observedF(target: TargetF): Int = target.observed()
 def readD(target: TargetD): Double = target.get()
 def resetD(target: TargetD): Unit = target.reset()
 def observedD(target: TargetD): Int = target.observed()
}

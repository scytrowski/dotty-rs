package example
class TargetI {private var current: Int = 0;private var hits: Int = 0;def get(): Int = current;def observed(): Int = hits
def toI(value: Int): Int = {current = value;hits = hits + 1;value}
def toB(value: Int): Boolean = {current = value;hits = hits + 1;true}
def toL(value: Int): Long = {current = value;hits = hits + 1;9000000000L}
def toF(value: Int): Float = {current = value;hits = hits + 1;-0.0f}
def toD(value: Int): Double = {current = value;hits = hits + 1;-0.0d}
def toU(value: Int): Unit = {current = value;hits = hits + 1;()}
}
class HolderI(target: TargetI) {private val inner: TargetI = target
def toI(value: Int): Int = inner.toI(value)
def toB(value: Int): Boolean = inner.toB(value)
def toL(value: Int): Long = inner.toL(value)
def toF(value: Int): Float = inner.toF(value)
def toD(value: Int): Double = inner.toD(value)
def toU(value: Int): Unit = inner.toU(value)
def wide(unusedLong: Long,unusedDouble: Double,value: Int,unusedInt: Int): Int = inner.toI(value)
def parenthesized(value: Int): Int = (inner.toI(value))
}
class TargetB {private var current: Boolean = false;private var hits: Int = 0;def get(): Boolean = current;def observed(): Int = hits
def toI(value: Boolean): Int = {current = value;hits = hits + 1;42}
def toB(value: Boolean): Boolean = {current = value;hits = hits + 1;value}
def toL(value: Boolean): Long = {current = value;hits = hits + 1;9000000000L}
def toF(value: Boolean): Float = {current = value;hits = hits + 1;-0.0f}
def toD(value: Boolean): Double = {current = value;hits = hits + 1;-0.0d}
def toU(value: Boolean): Unit = {current = value;hits = hits + 1;()}
}
class HolderB(target: TargetB) {private val inner: TargetB = target
def toI(value: Boolean): Int = inner.toI(value)
def toB(value: Boolean): Boolean = inner.toB(value)
def toL(value: Boolean): Long = inner.toL(value)
def toF(value: Boolean): Float = inner.toF(value)
def toD(value: Boolean): Double = inner.toD(value)
def toU(value: Boolean): Unit = inner.toU(value)
def wide(unusedLong: Long,unusedDouble: Double,value: Boolean,unusedInt: Int): Boolean = inner.toB(value)
def parenthesized(value: Boolean): Boolean = (inner.toB(value))
}
class TargetL {private var current: Long = 0L;private var hits: Int = 0;def get(): Long = current;def observed(): Int = hits
def toI(value: Long): Int = {current = value;hits = hits + 1;42}
def toB(value: Long): Boolean = {current = value;hits = hits + 1;true}
def toL(value: Long): Long = {current = value;hits = hits + 1;value}
def toF(value: Long): Float = {current = value;hits = hits + 1;-0.0f}
def toD(value: Long): Double = {current = value;hits = hits + 1;-0.0d}
def toU(value: Long): Unit = {current = value;hits = hits + 1;()}
}
class HolderL(target: TargetL) {private val inner: TargetL = target
def toI(value: Long): Int = inner.toI(value)
def toB(value: Long): Boolean = inner.toB(value)
def toL(value: Long): Long = inner.toL(value)
def toF(value: Long): Float = inner.toF(value)
def toD(value: Long): Double = inner.toD(value)
def toU(value: Long): Unit = inner.toU(value)
def wide(unusedLong: Long,unusedDouble: Double,value: Long,unusedInt: Int): Long = inner.toL(value)
def parenthesized(value: Long): Long = (inner.toL(value))
}
class TargetF {private var current: Float = 0.0f;private var hits: Int = 0;def get(): Float = current;def observed(): Int = hits
def toI(value: Float): Int = {current = value;hits = hits + 1;42}
def toB(value: Float): Boolean = {current = value;hits = hits + 1;true}
def toL(value: Float): Long = {current = value;hits = hits + 1;9000000000L}
def toF(value: Float): Float = {current = value;hits = hits + 1;value}
def toD(value: Float): Double = {current = value;hits = hits + 1;-0.0d}
def toU(value: Float): Unit = {current = value;hits = hits + 1;()}
}
class HolderF(target: TargetF) {private val inner: TargetF = target
def toI(value: Float): Int = inner.toI(value)
def toB(value: Float): Boolean = inner.toB(value)
def toL(value: Float): Long = inner.toL(value)
def toF(value: Float): Float = inner.toF(value)
def toD(value: Float): Double = inner.toD(value)
def toU(value: Float): Unit = inner.toU(value)
def wide(unusedLong: Long,unusedDouble: Double,value: Float,unusedInt: Int): Float = inner.toF(value)
def parenthesized(value: Float): Float = (inner.toF(value))
}
class TargetD {private var current: Double = 0.0d;private var hits: Int = 0;def get(): Double = current;def observed(): Int = hits
def toI(value: Double): Int = {current = value;hits = hits + 1;42}
def toB(value: Double): Boolean = {current = value;hits = hits + 1;true}
def toL(value: Double): Long = {current = value;hits = hits + 1;9000000000L}
def toF(value: Double): Float = {current = value;hits = hits + 1;-0.0f}
def toD(value: Double): Double = {current = value;hits = hits + 1;value}
def toU(value: Double): Unit = {current = value;hits = hits + 1;()}
}
class HolderD(target: TargetD) {private val inner: TargetD = target
def toI(value: Double): Int = inner.toI(value)
def toB(value: Double): Boolean = inner.toB(value)
def toL(value: Double): Long = inner.toL(value)
def toF(value: Double): Float = inner.toF(value)
def toD(value: Double): Double = inner.toD(value)
def toU(value: Double): Unit = inner.toU(value)
def wide(unusedLong: Long,unusedDouble: Double,value: Double,unusedInt: Int): Double = inner.toD(value)
def parenthesized(value: Double): Double = (inner.toD(value))
}
class Reader {
def ItoI(target: TargetI,value: Int): Int = target.toI(value)
def ItoB(target: TargetI,value: Int): Boolean = target.toB(value)
def ItoL(target: TargetI,value: Int): Long = target.toL(value)
def ItoF(target: TargetI,value: Int): Float = target.toF(value)
def ItoD(target: TargetI,value: Int): Double = target.toD(value)
def ItoU(target: TargetI,value: Int): Unit = target.toU(value)
def reverseI(value: Int,target: TargetI): Int = target.toI(value)
def BtoI(target: TargetB,value: Boolean): Int = target.toI(value)
def BtoB(target: TargetB,value: Boolean): Boolean = target.toB(value)
def BtoL(target: TargetB,value: Boolean): Long = target.toL(value)
def BtoF(target: TargetB,value: Boolean): Float = target.toF(value)
def BtoD(target: TargetB,value: Boolean): Double = target.toD(value)
def BtoU(target: TargetB,value: Boolean): Unit = target.toU(value)
def reverseB(value: Boolean,target: TargetB): Boolean = target.toB(value)
def LtoI(target: TargetL,value: Long): Int = target.toI(value)
def LtoB(target: TargetL,value: Long): Boolean = target.toB(value)
def LtoL(target: TargetL,value: Long): Long = target.toL(value)
def LtoF(target: TargetL,value: Long): Float = target.toF(value)
def LtoD(target: TargetL,value: Long): Double = target.toD(value)
def LtoU(target: TargetL,value: Long): Unit = target.toU(value)
def reverseL(value: Long,target: TargetL): Long = target.toL(value)
def FtoI(target: TargetF,value: Float): Int = target.toI(value)
def FtoB(target: TargetF,value: Float): Boolean = target.toB(value)
def FtoL(target: TargetF,value: Float): Long = target.toL(value)
def FtoF(target: TargetF,value: Float): Float = target.toF(value)
def FtoD(target: TargetF,value: Float): Double = target.toD(value)
def FtoU(target: TargetF,value: Float): Unit = target.toU(value)
def reverseF(value: Float,target: TargetF): Float = target.toF(value)
def DtoI(target: TargetD,value: Double): Int = target.toI(value)
def DtoB(target: TargetD,value: Double): Boolean = target.toB(value)
def DtoL(target: TargetD,value: Double): Long = target.toL(value)
def DtoF(target: TargetD,value: Double): Float = target.toF(value)
def DtoD(target: TargetD,value: Double): Double = target.toD(value)
def DtoU(target: TargetD,value: Double): Unit = target.toU(value)
def reverseD(value: Double,target: TargetD): Double = target.toD(value)
}

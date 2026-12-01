package example
class Target {private var hits: Int = 0;def observed(): Int = hits
private var leftI: Int = 0
private var rightI: Int = 0
def readLeftI(): Int = leftI
def readRightI(): Int = rightI
private var leftB: Boolean = false
private var rightB: Boolean = false
def readLeftB(): Boolean = leftB
def readRightB(): Boolean = rightB
private var leftL: Long = 0L
private var rightL: Long = 0L
def readLeftL(): Long = leftL
def readRightL(): Long = rightL
private var leftF: Float = 0.0f
private var rightF: Float = 0.0f
def readLeftF(): Float = leftF
def readRightF(): Float = rightF
private var leftD: Double = 0.0d
private var rightD: Double = 0.0d
def readLeftD(): Double = leftD
def readRightD(): Double = rightD
def pairII(left: Int,right: Int): Int = {leftI=left;rightI=right;hits=hits+1;right}
def pairIB(left: Int,right: Boolean): Boolean = {leftI=left;rightB=right;hits=hits+1;right}
def pairIL(left: Int,right: Long): Long = {leftI=left;rightL=right;hits=hits+1;right}
def pairIF(left: Int,right: Float): Float = {leftI=left;rightF=right;hits=hits+1;right}
def pairID(left: Int,right: Double): Double = {leftI=left;rightD=right;hits=hits+1;right}
def pairBI(left: Boolean,right: Int): Int = {leftB=left;rightI=right;hits=hits+1;right}
def pairBB(left: Boolean,right: Boolean): Boolean = {leftB=left;rightB=right;hits=hits+1;right}
def pairBL(left: Boolean,right: Long): Long = {leftB=left;rightL=right;hits=hits+1;right}
def pairBF(left: Boolean,right: Float): Float = {leftB=left;rightF=right;hits=hits+1;right}
def pairBD(left: Boolean,right: Double): Double = {leftB=left;rightD=right;hits=hits+1;right}
def pairLI(left: Long,right: Int): Int = {leftL=left;rightI=right;hits=hits+1;right}
def pairLB(left: Long,right: Boolean): Boolean = {leftL=left;rightB=right;hits=hits+1;right}
def pairLL(left: Long,right: Long): Long = {leftL=left;rightL=right;hits=hits+1;right}
def pairLF(left: Long,right: Float): Float = {leftL=left;rightF=right;hits=hits+1;right}
def pairLD(left: Long,right: Double): Double = {leftL=left;rightD=right;hits=hits+1;right}
def pairFI(left: Float,right: Int): Int = {leftF=left;rightI=right;hits=hits+1;right}
def pairFB(left: Float,right: Boolean): Boolean = {leftF=left;rightB=right;hits=hits+1;right}
def pairFL(left: Float,right: Long): Long = {leftF=left;rightL=right;hits=hits+1;right}
def pairFF(left: Float,right: Float): Float = {leftF=left;rightF=right;hits=hits+1;right}
def pairFD(left: Float,right: Double): Double = {leftF=left;rightD=right;hits=hits+1;right}
def pairDI(left: Double,right: Int): Int = {leftD=left;rightI=right;hits=hits+1;right}
def pairDB(left: Double,right: Boolean): Boolean = {leftD=left;rightB=right;hits=hits+1;right}
def pairDL(left: Double,right: Long): Long = {leftD=left;rightL=right;hits=hits+1;right}
def pairDF(left: Double,right: Float): Float = {leftD=left;rightF=right;hits=hits+1;right}
def pairDD(left: Double,right: Double): Double = {leftD=left;rightD=right;hits=hits+1;right}
def storeI(left: Int,right: Int): Unit = {leftI=left;rightI=right;hits=hits+1;()}
def storeB(left: Boolean,right: Boolean): Unit = {leftB=left;rightB=right;hits=hits+1;()}
def storeL(left: Long,right: Long): Unit = {leftL=left;rightL=right;hits=hits+1;()}
def storeF(left: Float,right: Float): Unit = {leftF=left;rightF=right;hits=hits+1;()}
def storeD(left: Double,right: Double): Unit = {leftD=left;rightD=right;hits=hits+1;()}
}
class Holder(target: Target) {private val inner: Target = target
def pairII(left: Int,right: Int): Int = inner.pairII(left,right)
def pairIB(left: Int,right: Boolean): Boolean = inner.pairIB(left,right)
def pairIL(left: Int,right: Long): Long = inner.pairIL(left,right)
def pairIF(left: Int,right: Float): Float = inner.pairIF(left,right)
def pairID(left: Int,right: Double): Double = inner.pairID(left,right)
def pairBI(left: Boolean,right: Int): Int = inner.pairBI(left,right)
def pairBB(left: Boolean,right: Boolean): Boolean = inner.pairBB(left,right)
def pairBL(left: Boolean,right: Long): Long = inner.pairBL(left,right)
def pairBF(left: Boolean,right: Float): Float = inner.pairBF(left,right)
def pairBD(left: Boolean,right: Double): Double = inner.pairBD(left,right)
def pairLI(left: Long,right: Int): Int = inner.pairLI(left,right)
def pairLB(left: Long,right: Boolean): Boolean = inner.pairLB(left,right)
def pairLL(left: Long,right: Long): Long = inner.pairLL(left,right)
def pairLF(left: Long,right: Float): Float = inner.pairLF(left,right)
def pairLD(left: Long,right: Double): Double = inner.pairLD(left,right)
def pairFI(left: Float,right: Int): Int = inner.pairFI(left,right)
def pairFB(left: Float,right: Boolean): Boolean = inner.pairFB(left,right)
def pairFL(left: Float,right: Long): Long = inner.pairFL(left,right)
def pairFF(left: Float,right: Float): Float = inner.pairFF(left,right)
def pairFD(left: Float,right: Double): Double = inner.pairFD(left,right)
def pairDI(left: Double,right: Int): Int = inner.pairDI(left,right)
def pairDB(left: Double,right: Boolean): Boolean = inner.pairDB(left,right)
def pairDL(left: Double,right: Long): Long = inner.pairDL(left,right)
def pairDF(left: Double,right: Float): Float = inner.pairDF(left,right)
def pairDD(left: Double,right: Double): Double = inner.pairDD(left,right)
def storeI(left: Int,right: Int): Unit = inner.storeI(left,right)
def wideI(noiseLong: Long,left: Int,noiseDouble: Double,right: Int,noiseInt: Int): Int = inner.pairII(left,right)
def parenthesizedI(left: Int,right: Int): Int = (inner.pairII(left,right))
def storeB(left: Boolean,right: Boolean): Unit = inner.storeB(left,right)
def wideB(noiseLong: Long,left: Boolean,noiseDouble: Double,right: Boolean,noiseInt: Int): Boolean = inner.pairBB(left,right)
def parenthesizedB(left: Boolean,right: Boolean): Boolean = (inner.pairBB(left,right))
def storeL(left: Long,right: Long): Unit = inner.storeL(left,right)
def wideL(noiseLong: Long,left: Long,noiseDouble: Double,right: Long,noiseInt: Int): Long = inner.pairLL(left,right)
def parenthesizedL(left: Long,right: Long): Long = (inner.pairLL(left,right))
def storeF(left: Float,right: Float): Unit = inner.storeF(left,right)
def wideF(noiseLong: Long,left: Float,noiseDouble: Double,right: Float,noiseInt: Int): Float = inner.pairFF(left,right)
def parenthesizedF(left: Float,right: Float): Float = (inner.pairFF(left,right))
def storeD(left: Double,right: Double): Unit = inner.storeD(left,right)
def wideD(noiseLong: Long,left: Double,noiseDouble: Double,right: Double,noiseInt: Int): Double = inner.pairDD(left,right)
def parenthesizedD(left: Double,right: Double): Double = (inner.pairDD(left,right))
def repeatI(value: Int): Int = inner.pairII(value,value)
def repeatB(value: Boolean): Boolean = inner.pairBB(value,value)
def repeatL(value: Long): Long = inner.pairLL(value,value)
def repeatF(value: Float): Float = inner.pairFF(value,value)
def repeatD(value: Double): Double = inner.pairDD(value,value)
}
class Reader {
def pairII(target: Target,left: Int,right: Int): Int = target.pairII(left,right)
def pairIB(target: Target,left: Int,right: Boolean): Boolean = target.pairIB(left,right)
def pairIL(target: Target,left: Int,right: Long): Long = target.pairIL(left,right)
def pairIF(target: Target,left: Int,right: Float): Float = target.pairIF(left,right)
def pairID(target: Target,left: Int,right: Double): Double = target.pairID(left,right)
def pairBI(target: Target,left: Boolean,right: Int): Int = target.pairBI(left,right)
def pairBB(target: Target,left: Boolean,right: Boolean): Boolean = target.pairBB(left,right)
def pairBL(target: Target,left: Boolean,right: Long): Long = target.pairBL(left,right)
def pairBF(target: Target,left: Boolean,right: Float): Float = target.pairBF(left,right)
def pairBD(target: Target,left: Boolean,right: Double): Double = target.pairBD(left,right)
def pairLI(target: Target,left: Long,right: Int): Int = target.pairLI(left,right)
def pairLB(target: Target,left: Long,right: Boolean): Boolean = target.pairLB(left,right)
def pairLL(target: Target,left: Long,right: Long): Long = target.pairLL(left,right)
def pairLF(target: Target,left: Long,right: Float): Float = target.pairLF(left,right)
def pairLD(target: Target,left: Long,right: Double): Double = target.pairLD(left,right)
def pairFI(target: Target,left: Float,right: Int): Int = target.pairFI(left,right)
def pairFB(target: Target,left: Float,right: Boolean): Boolean = target.pairFB(left,right)
def pairFL(target: Target,left: Float,right: Long): Long = target.pairFL(left,right)
def pairFF(target: Target,left: Float,right: Float): Float = target.pairFF(left,right)
def pairFD(target: Target,left: Float,right: Double): Double = target.pairFD(left,right)
def pairDI(target: Target,left: Double,right: Int): Int = target.pairDI(left,right)
def pairDB(target: Target,left: Double,right: Boolean): Boolean = target.pairDB(left,right)
def pairDL(target: Target,left: Double,right: Long): Long = target.pairDL(left,right)
def pairDF(target: Target,left: Double,right: Float): Float = target.pairDF(left,right)
def pairDD(target: Target,left: Double,right: Double): Double = target.pairDD(left,right)
def storeI(target: Target,left: Int,right: Int): Unit = target.storeI(left,right)
def middleI(left: Int,target: Target,right: Int): Int = target.pairII(left,right)
def lastI(left: Int,right: Int,target: Target): Int = target.pairII(left,right)
def repeatI(target: Target,value: Int): Int = target.pairII(value,value)
def storeB(target: Target,left: Boolean,right: Boolean): Unit = target.storeB(left,right)
def middleB(left: Boolean,target: Target,right: Boolean): Boolean = target.pairBB(left,right)
def lastB(left: Boolean,right: Boolean,target: Target): Boolean = target.pairBB(left,right)
def repeatB(target: Target,value: Boolean): Boolean = target.pairBB(value,value)
def storeL(target: Target,left: Long,right: Long): Unit = target.storeL(left,right)
def middleL(left: Long,target: Target,right: Long): Long = target.pairLL(left,right)
def lastL(left: Long,right: Long,target: Target): Long = target.pairLL(left,right)
def repeatL(target: Target,value: Long): Long = target.pairLL(value,value)
def storeF(target: Target,left: Float,right: Float): Unit = target.storeF(left,right)
def middleF(left: Float,target: Target,right: Float): Float = target.pairFF(left,right)
def lastF(left: Float,right: Float,target: Target): Float = target.pairFF(left,right)
def repeatF(target: Target,value: Float): Float = target.pairFF(value,value)
def storeD(target: Target,left: Double,right: Double): Unit = target.storeD(left,right)
def middleD(left: Double,target: Target,right: Double): Double = target.pairDD(left,right)
def lastD(left: Double,right: Double,target: Target): Double = target.pairDD(left,right)
def repeatD(target: Target,value: Double): Double = target.pairDD(value,value)
def swapI(target: Target,left: Int,right: Int): Int = target.pairII(right,left)
def swapB(target: Target,left: Boolean,right: Boolean): Boolean = target.pairBB(right,left)
def swapL(target: Target,left: Long,right: Long): Long = target.pairLL(right,left)
def swapF(target: Target,left: Float,right: Float): Float = target.pairFF(right,left)
def swapD(target: Target,left: Double,right: Double): Double = target.pairDD(right,left)
}

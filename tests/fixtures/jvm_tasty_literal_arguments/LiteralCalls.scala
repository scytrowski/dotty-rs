package example
class Target {private var hits: Int = 0;def observed(): Int = hits
private var leftI: Int = 0;private var rightI: Int = 0
def readLeftI(): Int = leftI;def readRightI(): Int = rightI
def unaryI(value: Int): Int = {rightI=value;hits=hits+1;value}
def storeI(left: Int,right: Int): Unit = {leftI=left;rightI=right;hits=hits+1;()}
private var leftB: Boolean = false;private var rightB: Boolean = false
def readLeftB(): Boolean = leftB;def readRightB(): Boolean = rightB
def unaryB(value: Boolean): Boolean = {rightB=value;hits=hits+1;value}
def storeB(left: Boolean,right: Boolean): Unit = {leftB=left;rightB=right;hits=hits+1;()}
private var leftL: Long = 0L;private var rightL: Long = 0L
def readLeftL(): Long = leftL;def readRightL(): Long = rightL
def unaryL(value: Long): Long = {rightL=value;hits=hits+1;value}
def storeL(left: Long,right: Long): Unit = {leftL=left;rightL=right;hits=hits+1;()}
private var leftF: Float = 0.0f;private var rightF: Float = 0.0f
def readLeftF(): Float = leftF;def readRightF(): Float = rightF
def unaryF(value: Float): Float = {rightF=value;hits=hits+1;value}
def storeF(left: Float,right: Float): Unit = {leftF=left;rightF=right;hits=hits+1;()}
private var leftD: Double = 0.0d;private var rightD: Double = 0.0d
def readLeftD(): Double = leftD;def readRightD(): Double = rightD
def unaryD(value: Double): Double = {rightD=value;hits=hits+1;value}
def storeD(left: Double,right: Double): Unit = {leftD=left;rightD=right;hits=hits+1;()}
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
}
class Holder(target: Target) {private val inner: Target = target
def pairII(right: Int): Int = inner.pairII(32768,right)
def pairIB(right: Boolean): Boolean = inner.pairIB(32768,right)
def pairIL(right: Long): Long = inner.pairIL(32768,right)
def pairIF(right: Float): Float = inner.pairIF(32768,right)
def pairID(right: Double): Double = inner.pairID(32768,right)
def pairBI(right: Int): Int = inner.pairBI(true,right)
def pairBB(right: Boolean): Boolean = inner.pairBB(true,right)
def pairBL(right: Long): Long = inner.pairBL(true,right)
def pairBF(right: Float): Float = inner.pairBF(true,right)
def pairBD(right: Double): Double = inner.pairBD(true,right)
def pairLI(right: Int): Int = inner.pairLI(4294967297L,right)
def pairLB(right: Boolean): Boolean = inner.pairLB(4294967297L,right)
def pairLL(right: Long): Long = inner.pairLL(4294967297L,right)
def pairLF(right: Float): Float = inner.pairLF(4294967297L,right)
def pairLD(right: Double): Double = inner.pairLD(4294967297L,right)
def pairFI(right: Int): Int = inner.pairFI(-0.0f,right)
def pairFB(right: Boolean): Boolean = inner.pairFB(-0.0f,right)
def pairFL(right: Long): Long = inner.pairFL(-0.0f,right)
def pairFF(right: Float): Float = inner.pairFF(-0.0f,right)
def pairFD(right: Double): Double = inner.pairFD(-0.0f,right)
def pairDI(right: Int): Int = inner.pairDI(4.9e-324,right)
def pairDB(right: Boolean): Boolean = inner.pairDB(4.9e-324,right)
def pairDL(right: Long): Long = inner.pairDL(4.9e-324,right)
def pairDF(right: Float): Float = inner.pairDF(4.9e-324,right)
def pairDD(right: Double): Double = inner.pairDD(4.9e-324,right)
def lit0(): Int = inner.unaryI(0)
def lit1(): Int = inner.unaryI(5)
def lit2(): Int = inner.unaryI(6)
def lit3(): Int = inner.unaryI(127)
def lit4(): Int = inner.unaryI(128)
def lit5(): Int = inner.unaryI(32767)
def lit6(): Int = inner.unaryI(32768)
def lit7(): Int = inner.unaryI(-2147483648)
def lit8(): Int = inner.unaryI(2147483647)
def lit9(): Int = inner.unaryI(0xffffffff)
def lit10(): Int = inner.unaryI(1_000)
def bothI(): Int = (inner.pairII(-2147483648,32768))
def storeI(): Unit = inner.storeI(32768,-2147483648)
def lit11(): Boolean = inner.unaryB(false)
def lit12(): Boolean = inner.unaryB(true)
def bothB(): Boolean = (inner.pairBB(false,true))
def storeB(): Unit = inner.storeB(true,false)
def lit13(): Long = inner.unaryL(0L)
def lit14(): Long = inner.unaryL(1L)
def lit15(): Long = inner.unaryL(-9223372036854775808L)
def lit16(): Long = inner.unaryL(9223372036854775807L)
def lit17(): Long = inner.unaryL(4294967297L)
def bothL(): Long = (inner.pairLL(-9223372036854775808L,4294967297L))
def storeL(): Unit = inner.storeL(4294967297L,-9223372036854775808L)
def lit18(): Float = inner.unaryF(0.0f)
def lit19(): Float = inner.unaryF(-0.0f)
def lit20(): Float = inner.unaryF(1.0f)
def lit21(): Float = inner.unaryF(2.0f)
def lit22(): Float = inner.unaryF(1.4e-45f)
def lit23(): Float = inner.unaryF(3.4028235e38f)
def bothF(): Float = (inner.pairFF(-0.0f,1.4e-45f))
def storeF(): Unit = inner.storeF(1.4e-45f,-0.0f)
def lit24(): Double = inner.unaryD(0.0d)
def lit25(): Double = inner.unaryD(-0.0d)
def lit26(): Double = inner.unaryD(1.0d)
def lit27(): Double = inner.unaryD(4.9e-324)
def lit28(): Double = inner.unaryD(1.7976931348623157e308d)
def bothD(): Double = (inner.pairDD(-0.0d,4.9e-324))
def storeD(): Unit = inner.storeD(4.9e-324,-0.0d)
}
class Reader {
def pairII(left: Int,target: Target): Int = target.pairII(left,32768)
def pairIB(left: Int,target: Target): Boolean = target.pairIB(left,true)
def pairIL(left: Int,target: Target): Long = target.pairIL(left,4294967297L)
def pairIF(left: Int,target: Target): Float = target.pairIF(left,-0.0f)
def pairID(left: Int,target: Target): Double = target.pairID(left,4.9e-324)
def pairBI(left: Boolean,target: Target): Int = target.pairBI(left,32768)
def pairBB(left: Boolean,target: Target): Boolean = target.pairBB(left,true)
def pairBL(left: Boolean,target: Target): Long = target.pairBL(left,4294967297L)
def pairBF(left: Boolean,target: Target): Float = target.pairBF(left,-0.0f)
def pairBD(left: Boolean,target: Target): Double = target.pairBD(left,4.9e-324)
def pairLI(left: Long,target: Target): Int = target.pairLI(left,32768)
def pairLB(left: Long,target: Target): Boolean = target.pairLB(left,true)
def pairLL(left: Long,target: Target): Long = target.pairLL(left,4294967297L)
def pairLF(left: Long,target: Target): Float = target.pairLF(left,-0.0f)
def pairLD(left: Long,target: Target): Double = target.pairLD(left,4.9e-324)
def pairFI(left: Float,target: Target): Int = target.pairFI(left,32768)
def pairFB(left: Float,target: Target): Boolean = target.pairFB(left,true)
def pairFL(left: Float,target: Target): Long = target.pairFL(left,4294967297L)
def pairFF(left: Float,target: Target): Float = target.pairFF(left,-0.0f)
def pairFD(left: Float,target: Target): Double = target.pairFD(left,4.9e-324)
def pairDI(left: Double,target: Target): Int = target.pairDI(left,32768)
def pairDB(left: Double,target: Target): Boolean = target.pairDB(left,true)
def pairDL(left: Double,target: Target): Long = target.pairDL(left,4294967297L)
def pairDF(left: Double,target: Target): Float = target.pairDF(left,-0.0f)
def pairDD(left: Double,target: Target): Double = target.pairDD(left,4.9e-324)
def lit0(target: Target): Int = target.unaryI(0)
def lit1(target: Target): Int = target.unaryI(5)
def lit2(target: Target): Int = target.unaryI(6)
def lit3(target: Target): Int = target.unaryI(127)
def lit4(target: Target): Int = target.unaryI(128)
def lit5(target: Target): Int = target.unaryI(32767)
def lit6(target: Target): Int = target.unaryI(32768)
def lit7(target: Target): Int = target.unaryI(-2147483648)
def lit8(target: Target): Int = target.unaryI(2147483647)
def lit9(target: Target): Int = target.unaryI(0xffffffff)
def lit10(target: Target): Int = target.unaryI(1_000)
def bothI(target: Target): Int = target.pairII(32768,-2147483648)
def storeI(target: Target): Unit = target.storeI(-2147483648,32768)
def lit11(target: Target): Boolean = target.unaryB(false)
def lit12(target: Target): Boolean = target.unaryB(true)
def bothB(target: Target): Boolean = target.pairBB(true,false)
def storeB(target: Target): Unit = target.storeB(false,true)
def lit13(target: Target): Long = target.unaryL(0L)
def lit14(target: Target): Long = target.unaryL(1L)
def lit15(target: Target): Long = target.unaryL(-9223372036854775808L)
def lit16(target: Target): Long = target.unaryL(9223372036854775807L)
def lit17(target: Target): Long = target.unaryL(4294967297L)
def bothL(target: Target): Long = target.pairLL(4294967297L,-9223372036854775808L)
def storeL(target: Target): Unit = target.storeL(-9223372036854775808L,4294967297L)
def lit18(target: Target): Float = target.unaryF(0.0f)
def lit19(target: Target): Float = target.unaryF(-0.0f)
def lit20(target: Target): Float = target.unaryF(1.0f)
def lit21(target: Target): Float = target.unaryF(2.0f)
def lit22(target: Target): Float = target.unaryF(1.4e-45f)
def lit23(target: Target): Float = target.unaryF(3.4028235e38f)
def bothF(target: Target): Float = target.pairFF(1.4e-45f,-0.0f)
def storeF(target: Target): Unit = target.storeF(-0.0f,1.4e-45f)
def lit24(target: Target): Double = target.unaryD(0.0d)
def lit25(target: Target): Double = target.unaryD(-0.0d)
def lit26(target: Target): Double = target.unaryD(1.0d)
def lit27(target: Target): Double = target.unaryD(4.9e-324)
def lit28(target: Target): Double = target.unaryD(1.7976931348623157e308d)
def bothD(target: Target): Double = target.pairDD(4.9e-324,-0.0d)
def storeD(target: Target): Unit = target.storeD(-0.0d,4.9e-324)
}

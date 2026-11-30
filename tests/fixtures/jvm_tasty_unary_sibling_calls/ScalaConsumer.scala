object ScalaConsumer {var checks=0;def check(b:Boolean):Unit={assert(b,"check "+checks);checks+=1};def npe(f: =>Any):Unit={try{f;throw new AssertionError("missing NPE")}catch{case _:NullPointerException=>checks+=1}};def main(args:Array[String]):Unit={val reader=new example.Reader()
for(seed<-Array[Int](-2147483648,2147483647,1,-7)){
val target=new example.TargetI();val holder=new example.HolderI(target);var calls=0
check(target.observed() == 0)
check(reader.ItoI(target,seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toI(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.ItoB(target,seed) == true)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toB(seed) == true)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.ItoL(target,seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toL(seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(reader.ItoF(target,seed)) else java.lang.Float.floatToRawIntBits(reader.ItoF(target,seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(holder.toF(seed)) else java.lang.Float.floatToRawIntBits(holder.toF(seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(reader.ItoD(target,seed)) else java.lang.Double.doubleToRawLongBits(reader.ItoD(target,seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(holder.toD(seed)) else java.lang.Double.doubleToRawLongBits(holder.toD(seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
reader.ItoU(target,seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
holder.toU(seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.reverseI(seed,target) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.wide(9000000000L,-0.0d,seed,42) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.parenthesized(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
val other=new example.TargetI();val alias=new example.HolderI(target);val before=target.observed()
alias.toU(seed)
check(target.observed() == before+1)
check(other.observed() == 0)
}
npe(reader.ItoI(null,0))
npe(reader.ItoU(null,0))
npe(new example.HolderI(null).toI(0))
npe(new example.HolderI(null).toU(0))
for(seed<-Array[Boolean](false,true)){
val target=new example.TargetB();val holder=new example.HolderB(target);var calls=0
check(target.observed() == 0)
check(reader.BtoI(target,seed) == 42)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toI(seed) == 42)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.BtoB(target,seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toB(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.BtoL(target,seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toL(seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(reader.BtoF(target,seed)) else java.lang.Float.floatToRawIntBits(reader.BtoF(target,seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(holder.toF(seed)) else java.lang.Float.floatToRawIntBits(holder.toF(seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(reader.BtoD(target,seed)) else java.lang.Double.doubleToRawLongBits(reader.BtoD(target,seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(holder.toD(seed)) else java.lang.Double.doubleToRawLongBits(holder.toD(seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
reader.BtoU(target,seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
holder.toU(seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.reverseB(seed,target) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.wide(9000000000L,-0.0d,seed,42) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.parenthesized(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
val other=new example.TargetB();val alias=new example.HolderB(target);val before=target.observed()
alias.toU(seed)
check(target.observed() == before+1)
check(other.observed() == 0)
}
npe(reader.BtoB(null,false))
npe(reader.BtoU(null,false))
npe(new example.HolderB(null).toB(false))
npe(new example.HolderB(null).toU(false))
for(seed<-Array[Long](-9223372036854775808L,9223372036854775807L,4294967297L,1L)){
val target=new example.TargetL();val holder=new example.HolderL(target);var calls=0
check(target.observed() == 0)
check(reader.LtoI(target,seed) == 42)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toI(seed) == 42)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.LtoB(target,seed) == true)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toB(seed) == true)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.LtoL(target,seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.toL(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(reader.LtoF(target,seed)) else java.lang.Float.floatToRawIntBits(reader.LtoF(target,seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(holder.toF(seed)) else java.lang.Float.floatToRawIntBits(holder.toF(seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(reader.LtoD(target,seed)) else java.lang.Double.doubleToRawLongBits(reader.LtoD(target,seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(holder.toD(seed)) else java.lang.Double.doubleToRawLongBits(holder.toD(seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
reader.LtoU(target,seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
holder.toU(seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(reader.reverseL(seed,target) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.wide(9000000000L,-0.0d,seed,42) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
check(holder.parenthesized(seed) == seed)
calls+=1
check(target.observed() == calls)
check(target.get() == seed)
val other=new example.TargetL();val alias=new example.HolderL(target);val before=target.observed()
alias.toU(seed)
check(target.observed() == before+1)
check(other.observed() == 0)
}
npe(reader.LtoL(null,0L))
npe(reader.LtoU(null,0L))
npe(new example.HolderL(null).toL(0L))
npe(new example.HolderL(null).toU(0L))
for(seed<-Array[Float](-0.0f,0.0f,java.lang.Float.MIN_VALUE,java.lang.Float.MAX_VALUE,java.lang.Float.NEGATIVE_INFINITY,java.lang.Float.POSITIVE_INFINITY,java.lang.Float.NaN)){
val target=new example.TargetF();val holder=new example.HolderF(target);var calls=0
check(target.observed() == 0)
check(reader.FtoI(target,seed) == 42)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check(holder.toI(seed) == 42)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check(reader.FtoB(target,seed) == true)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check(holder.toB(seed) == true)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check(reader.FtoL(target,seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check(holder.toL(seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(reader.FtoF(target,seed)) else java.lang.Float.floatToRawIntBits(reader.FtoF(target,seed))==java.lang.Float.floatToRawIntBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(holder.toF(seed)) else java.lang.Float.floatToRawIntBits(holder.toF(seed))==java.lang.Float.floatToRawIntBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(reader.FtoD(target,seed)) else java.lang.Double.doubleToRawLongBits(reader.FtoD(target,seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Double.isNaN(-0.0d) then java.lang.Double.isNaN(holder.toD(seed)) else java.lang.Double.doubleToRawLongBits(holder.toD(seed))==java.lang.Double.doubleToRawLongBits(-0.0d)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
reader.FtoU(target,seed)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
holder.toU(seed)
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(reader.reverseF(seed,target)) else java.lang.Float.floatToRawIntBits(reader.reverseF(seed,target))==java.lang.Float.floatToRawIntBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(holder.wide(9000000000L,-0.0d,seed,42)) else java.lang.Float.floatToRawIntBits(holder.wide(9000000000L,-0.0d,seed,42))==java.lang.Float.floatToRawIntBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(holder.parenthesized(seed)) else java.lang.Float.floatToRawIntBits(holder.parenthesized(seed))==java.lang.Float.floatToRawIntBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Float.isNaN(seed) then java.lang.Float.isNaN(target.get()) else java.lang.Float.floatToRawIntBits(target.get())==java.lang.Float.floatToRawIntBits(seed)))
val other=new example.TargetF();val alias=new example.HolderF(target);val before=target.observed()
alias.toU(seed)
check(target.observed() == before+1)
check(other.observed() == 0)
}
npe(reader.FtoF(null,0.0f))
npe(reader.FtoU(null,0.0f))
npe(new example.HolderF(null).toF(0.0f))
npe(new example.HolderF(null).toU(0.0f))
for(seed<-Array[Double](-0.0d,0.0d,java.lang.Double.MIN_VALUE,java.lang.Double.MAX_VALUE,java.lang.Double.NEGATIVE_INFINITY,java.lang.Double.POSITIVE_INFINITY,java.lang.Double.NaN)){
val target=new example.TargetD();val holder=new example.HolderD(target);var calls=0
check(target.observed() == 0)
check(reader.DtoI(target,seed) == 42)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check(holder.toI(seed) == 42)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check(reader.DtoB(target,seed) == true)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check(holder.toB(seed) == true)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check(reader.DtoL(target,seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check(holder.toL(seed) == 9000000000L)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(reader.DtoF(target,seed)) else java.lang.Float.floatToRawIntBits(reader.DtoF(target,seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Float.isNaN(-0.0f) then java.lang.Float.isNaN(holder.toF(seed)) else java.lang.Float.floatToRawIntBits(holder.toF(seed))==java.lang.Float.floatToRawIntBits(-0.0f)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(reader.DtoD(target,seed)) else java.lang.Double.doubleToRawLongBits(reader.DtoD(target,seed))==java.lang.Double.doubleToRawLongBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(holder.toD(seed)) else java.lang.Double.doubleToRawLongBits(holder.toD(seed))==java.lang.Double.doubleToRawLongBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
reader.DtoU(target,seed)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
holder.toU(seed)
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(reader.reverseD(seed,target)) else java.lang.Double.doubleToRawLongBits(reader.reverseD(seed,target))==java.lang.Double.doubleToRawLongBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(holder.wide(9000000000L,-0.0d,seed,42)) else java.lang.Double.doubleToRawLongBits(holder.wide(9000000000L,-0.0d,seed,42))==java.lang.Double.doubleToRawLongBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(holder.parenthesized(seed)) else java.lang.Double.doubleToRawLongBits(holder.parenthesized(seed))==java.lang.Double.doubleToRawLongBits(seed)))
calls+=1
check(target.observed() == calls)
check((if java.lang.Double.isNaN(seed) then java.lang.Double.isNaN(target.get()) else java.lang.Double.doubleToRawLongBits(target.get())==java.lang.Double.doubleToRawLongBits(seed)))
val other=new example.TargetD();val alias=new example.HolderD(target);val before=target.observed()
alias.toU(seed)
check(target.observed() == before+1)
check(other.observed() == 0)
}
npe(reader.DtoD(null,0.0d))
npe(reader.DtoU(null,0.0d))
npe(new example.HolderD(null).toD(0.0d))
npe(new example.HolderD(null).toU(0.0d))
assert(checks==1124);println("OK "+checks+" checks")}}

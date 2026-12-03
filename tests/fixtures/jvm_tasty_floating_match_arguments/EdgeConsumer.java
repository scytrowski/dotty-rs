import example.*;
public final class EdgeConsumer {
  static int checks;
  static void check(boolean value){checks++;if(!value)throw new AssertionError("check "+checks);}
  static int arm(double key,boolean flag,boolean other){
    if(key==0)return flag?2:other?1:0;
    if(key==-1)return 2;
    return key==1.5||key==2&&flag?0:1;
  }
  static boolean same(float a,float b){return Float.isNaN(b)?Float.isNaN(a):Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean same(double a,double b){return Double.isNaN(b)?Double.isNaN(a):Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  public static void main(String[] args){
    Target t=new Target();Reader r=new Reader();Holder h=new Holder(t);
    for(double key:new double[]{0.0,-0.0,Double.NaN,Double.longBitsToDouble(0xfff8000000000123L),Double.POSITIVE_INFINITY,Double.NEGATIVE_INFINITY,Double.MIN_VALUE,-Double.MIN_VALUE,Double.MAX_VALUE,-Double.MAX_VALUE,Float.MIN_VALUE,-Float.MIN_VALUE,Float.MAX_VALUE,-Float.MAX_VALUE,1,1.5,2,-1,Math.nextUp(1.0),Math.nextUp(1.0f)})
    for(boolean flag:new boolean[]{false,true})for(boolean other:new boolean[]{false,true}){
      float f=(float)key;
      r.setFloatingKey(f);h.setFloatingKey(key);r.setFlag(flag);h.setFlag(flag);r.setOther(other);h.setOther(other);
      int fr=arm(f,flag,other),dr=arm(key,flag,other);
      int expected=fr==0?Integer.MIN_VALUE:fr==2?Integer.MAX_VALUE:13;
      int before=t.count();int ri=r.callInt(13,t);
      check(ri==expected);check(t.firstValueInt()==expected);check(t.secondValueInt()==13);check(t.count()==before+1);
      expected=dr==0?Integer.MIN_VALUE:dr==2?Integer.MAX_VALUE:13;
      before=t.count();ri=h.callInt(0L,-0.0d,13);
      check(ri==13);check(t.firstValueInt()==13);check(t.secondValueInt()==expected);check(t.count()==before+1);
      float fv=Float.intBitsToFloat(0x7fc00123),fe=fr==0?-0.0f:fr==2?Float.MIN_VALUE:fv;
      before=t.count();float rf=r.callFloat(fv,t);
      check(same(rf,fe));check(same(t.firstValueFloat(),fe));check(same(t.secondValueFloat(),fv));check(t.count()==before+1);
      double dv=Double.longBitsToDouble(0x7ff8000000000123L),de=dr==0?-0.0d:dr==2?Double.MIN_VALUE:dv;
      before=t.count();double rd=h.callDouble(0L,-0.0d,dv);
      check(same(rd,dv));check(same(t.firstValueDouble(),dv));check(same(t.secondValueDouble(),de));check(t.count()==before+1);
      fe=f==1&&flag?-0.0f:f;before=t.count();rf=r.identity(f,t);
      check(same(rf,fe));check(same(t.firstValueFloat(),fe));check(same(t.secondValueFloat(),f));check(t.count()==before+1);
      de=key==1&&flag?-0.0d:key;before=t.count();rd=h.identity(key,t);
      check(same(rd,de));check(same(t.firstValueDouble(),de));check(same(t.secondValueDouble(),key));check(t.count()==before+1);
      before=t.count();try{r.identity(f,null);check(false);}catch(NullPointerException ex){check(true);}check(t.count()==before);
      try{h.identity(key,null);check(false);}catch(NullPointerException ex){check(true);}check(t.count()==before);
    }
    System.out.println("OK "+checks+" checks");
  }
}

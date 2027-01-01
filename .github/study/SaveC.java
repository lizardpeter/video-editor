// Export one work unit to independently recoverable, address-indexed JSON lines.
//@category Local
import java.io.*;
import java.nio.file.*;
import java.util.*;
import com.google.gson.JsonObject;
import ghidra.app.script.GhidraScript;
import ghidra.app.decompiler.*;
import ghidra.program.model.listing.*;
import ghidra.program.model.address.*;
import ghidra.program.model.symbol.SourceType;
import ghidra.app.cmd.disassemble.DisassembleCommand;

public class SaveC extends GhidraScript {
 public void run() throws Exception {
  String[] args=getScriptArgs();
  Path out=Path.of(args[0]);
  String mod=currentProgram.getName().split("\\.")[0];
  int shard=Integer.parseInt(args[1]), parts=Integer.parseInt(args[2]);
  Address base=currentProgram.getImageBase();
  var fm=currentProgram.getFunctionManager();

  var work=new TreeMap<Long,Long>();
  var existing=fm.getFunctions(true);
  while(existing.hasNext()) {
   var f=existing.next();
   if(!f.isExternal()) work.put(f.getEntryPoint().subtract(base),0L);
  }
  Path seed=out.resolve(mod+".ranges");
  try(var aliases=Files.newBufferedWriter(out.resolve(mod+"-"+shard+".aliases"))){
  if(Files.exists(seed)) for(String l:Files.readAllLines(seed)){
   String[] s=l.split(" ");
   long begin=Long.parseLong(s[0]),end=Long.parseLong(s[1]);
   Function owner=fm.getFunctionContaining(base.add(begin));
   if(owner!=null && owner.getEntryPoint().subtract(base)!=begin){
    aliases.write(begin+" "+owner.getEntryPoint().subtract(base)+"\n");
    continue;
   }
   work.put(begin,end);
  }
  }
  var done=new HashSet<Long>();
  Path success=out.resolve(mod+"-"+shard+".jsonl");
  Path skip=out.resolve(mod+"-"+shard+".skip");
  if(Files.exists(skip)) for(String line:Files.readAllLines(skip))done.add(Long.parseLong(line));
  var decomp=new DecompInterface();
  decomp.setOptions(new DecompileOptions());
  decomp.toggleCCode(true);
  decomp.toggleSyntaxTree(false);
  if(!decomp.openProgram(currentProgram)) throw new IOException(decomp.getLastMessage());
  int serial=0,ok=0,failed=0,expected=0;
  try(var stream=Files.newBufferedWriter(success,StandardOpenOption.CREATE,StandardOpenOption.APPEND)){
   for(var item:work.entrySet()){
    if(serial++%parts!=shard)continue;
    expected++;
    long rva=item.getKey(),end=item.getValue();
    if(done.contains(rva))continue;
    monitor.checkCancelled();
    Address a=base.add(rva);
    JsonObject o=new JsonObject();
    o.addProperty("module",mod);
    o.addProperty("va",a.toString());
    o.addProperty("rva",rva);
    try {
     Function f=fm.getFunctionAt(a);
     if(f==null && end>rva){
      var body=new AddressSet(a,base.add(end-1));
      new DisassembleCommand(a,body,true).applyTo(currentProgram,monitor);
      f=fm.getFunctionAt(a);
      if(f==null)f=fm.createFunction(null,a,body,SourceType.DEFAULT);
     }
     if(f==null)throw new IOException("No function at start");
     o.addProperty("name",f.getName(true));
     var res=decomp.decompileFunction(f,Integer.parseInt(args[3]),monitor);
     if(res!=null && res.decompileCompleted() && res.getDecompiledFunction()!=null && !res.getDecompiledFunction().getC().isBlank()){
      o.addProperty("c",res.getDecompiledFunction().getC());ok++;
     }else{
      o.addProperty("error",res==null?"No result":res.getErrorMessage());failed++;
     }
    }catch(Exception ex){o.addProperty("error",ex.toString());failed++;}
    stream.write(o.toString()); stream.newLine();
    if((ok+failed)%50==0)stream.flush();
   }
  }finally{decomp.dispose();}
  Files.writeString(out.resolve(mod+"-"+shard+".done"),expected+" "+ok+" "+failed+"\n");
  println("SAVED "+mod+" "+shard+" "+expected+" "+ok+" "+failed);
 }
}

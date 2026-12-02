// Origin-local storage. Never persist media bytes or upload anything.
export class LocalLibrary {
  static open(){
    return new Promise((resolve,reject)=>{
      const request=indexedDB.open("video-editor",1);
      request.onupgradeneeded=()=>{
        const db=request.result;
        db.createObjectStore("fonts",{keyPath:"id"});
        db.createObjectStore("settings");
      };
      request.onerror=()=>reject(request.error);
      request.onblocked=()=>reject(Error("Close other editor tabs to upgrade local storage"));
      request.onsuccess=()=>resolve(new LocalLibrary(request.result));
    });
  }
  constructor(db){this.db=db;db.onversionchange=()=>db.close();}
  transaction(store,mode,fn){
    return new Promise((resolve,reject)=>{
      const tx=this.db.transaction(store,mode);
      let result;const req=fn(tx.objectStore(store));
      req.onsuccess=()=>{result=req.result;};
      tx.oncomplete=()=>resolve(result);
      tx.onerror=()=>reject(tx.error||req.error);tx.onabort=()=>reject(tx.error||Error("Storage transaction aborted"));
    });
  }
  fonts(){return this.transaction("fonts","readonly",s=>s.getAll());}
  saveFont(info,bytes){return this.transaction("fonts","readwrite",s=>s.put({id:info.id,info,bytes:new Uint8Array(bytes)}));}
  removeFont(id){return this.transaction("fonts","readwrite",s=>s.delete(id));}
  get(key){return this.transaction("settings","readonly",s=>s.get(key));}
  set(key,value){return this.transaction("settings","readwrite",s=>s.put(value,key));}
}

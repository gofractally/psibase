// Installed only in the isolated UI preview by the IDE's preview build.
import {useState,useRef} from "react";
import {initial,apply} from "../tests/preview.mjs";
export type {State, Receipt, Campaign} from "./state";
export function useFunding(){
 const [value,set]=useState(initial),current=useRef(value),[error,setError]=useState("");
 function run(op,args){
   try {current.current=apply(current.current,op,args);set(current.current);setError("");}
   catch(e){setError(e.message);throw e;}
 }
 return {state:{...value,balance:value.balances[value.user]},pending:false,error,
   create:async(title,story,goal)=>run("create",{title,story,goal}),
   donate:async(id,amount)=>run("donate",{id,amount}),
   close:async(id)=>run("close",{id}),
   switchAccount:name=>run("switch",{name})};
}

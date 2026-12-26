// Only the production build uses this module. PsiDE substitutes a separate
// component in the sandbox. No fake accounts or balances in the published UI.
import {useState,useEffect,useRef} from "react";
import {clientPlugin} from "@psibase/common-lib";
import {deskQuery} from "./generated/desk.pql";
import type {State} from "./state";
export type {State, Receipt, Campaign} from "./state";
type Methods={
  create:{args:{title:string;story:string;goal:string};result:string};
  donate:{args:{campaign:number;owner:string;amount:string};result:string};
  close:{args:{campaign:number};result:string};
};
const plugin=clientPlugin<Methods,Record<string,never>>();
const integer=(raw:unknown)=>{
  const value=Number(raw);
  if(!Number.isSafeInteger(value)||value<0)throw Error("An amount exceeds the supported range.");
  return value;
};
export function useFunding(){
  const [state,setState]=useState<State|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState("");
  const busy=useRef(false);
  const session=useRef(0);
  useEffect(()=>{
    let stop:(()=>void)|undefined;
    function open(){
      const n=++session.current;
      stop?.();setState(null);setError("");
      try{
        stop=plugin.live(deskQuery.request(),(item)=>{
          if(n!==session.current)return;
          try{
            const result=deskQuery.read(item.answer);
            if(result.kind==="refused")throw Error(result.reason);
            if(result.kind==="otherDefinitions")throw Error("Reopen Home to update this application.");
            const d=result.data?.desk;
            if(!d||result.errors?.length)throw Error(result.errors?.[0]?.message||"Campaigns unavailable.");
            setState({user:d.user,preview:false,balance:null,precision:integer(d.precision),
              campaigns:d.campaigns.map(c=>({...c,goal:integer(c.goal),raised:integer(c.raised)})),
              receipts:d.receipts.map(r=>({...r,amount:integer(r.amount)}))
            });setError("");
          }catch(e){setState(null);setError(String(e));}
        },(message)=>{if(n===session.current){setState(null);setError(message||"Connection closed.");}});
      }catch(e){setError(String(e));}
    }
    const end=plugin.onSession(open);open();
    return ()=>{++session.current;end();stop?.();};
  },[]);
  async function run(fn:()=>Promise<unknown>){
    if(!state?.user)throw Error("Sign in through Home first.");
    if(busy.current)throw Error("An operation is already in progress.");
    busy.current=true;setPending(true);setError("");
    const n=session.current;
    try{await fn();if(session.current!==n)throw Error("Account changed. Check your receipts.");}
    catch(e){if(session.current===n)setError(e instanceof Error?e.message:String(e));throw e;}
    finally{busy.current=false;setPending(false);}
  }
  return {state,pending,error,
    create:(title:string,story:string,goal:number)=>run(()=>plugin.call("create",{title,story,goal:String(integer(goal))})),
    donate:(id:number,amount:number)=>run(()=>{
      const c=state?.campaigns.find(c=>c.id===id);
      if(!c||c.closed)throw Error("Campaign closed or missing.");
      return plugin.call("donate",{campaign:id,owner:c.owner,amount:String(integer(amount))});
    }),
    close:(id:number)=>run(()=>plugin.call("close",{campaign:id})),
    switchAccount:(_name:string)=>{throw Error("Switch accounts in Home.");}
  };
}

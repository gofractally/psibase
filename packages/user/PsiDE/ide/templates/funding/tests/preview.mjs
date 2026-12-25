// Deterministic browser fixture. No live payments, browser storage or signing.
const start=[
 ["alice","A new roof for Cedar School","The children at Cedar School share a library with a leaking roof. Help local carpenters repair the rafters and protect the books before autumn.",120000,78400],
 ["carol","Replant the community orchard","Plant 80 heritage fruit trees and give our neighbors a shaded place to meet. Every gift supports trees, water and tools.",85000,32100],
 ["alice","A mobile clinic for the valley","Help the valley’s volunteer nurses bring primary care to families in outlying towns. Your gift keeps the clinic on the road.",190000,154500]
];
export const initial=()=>({preview:true,precision:2,user:"bob",balances:{alice:10000,bob:10000,carol:10000},
  campaigns:start.map(([owner,title,story,goal,raised],i)=>({id:i+1,owner,title,story,goal,raised,closed:false})),receipts:[]});
const require=(ok,reason)=>{if(!ok)throw Error(reason)};
const bytes=text=>new TextEncoder().encode(text.trim()).length;
export function apply(s,action,args){
 const {user,balances,campaigns,receipts}=s;
 if(action==="switch"){require(Object.hasOwn(balances,args.name),"Unknown test account.");return {...s,user:args.name};}
 const a=args.amount;
 if(action==="create"){
   const {title,story,goal}=args;
   require(bytes(title)>0&&bytes(title)<=80&&bytes(story)>0&&bytes(story)<=2000,"Check the title and story length.");
   require(Number.isSafeInteger(goal)&&goal>0&&goal<=100000000,"Invalid goal.");
   return {...s,campaigns:[{id:campaigns.length+1,owner:user,title:title.trim(),story:story.trim(),goal,raised:0,closed:false},...campaigns]};
 }
 const c=campaigns.find(x=>x.id===args.id);
 require(c&&!c.closed,"Campaign closed or missing.");
 const update=(fields)=>campaigns.map(x=>x===c?{...c,...fields}:x);
 if(action==="close"){
   require(user===c.owner,"Only the organizer can close this campaign.");
   return {...s,campaigns:update({closed:true})};
 }
 require(action==="donate"&&user!==c.owner,"You cannot give to your own campaign.");
 require(Number.isSafeInteger(a)&&a>0&&a<=c.goal-c.raised,"Check the amount remaining.");
 require(a<=balances[user],"Insufficient test PSI.");
 const raised=c.raised+a;
 return {...s,campaigns:update({raised,closed:raised===c.goal}),
   balances:{...balances,[user]:balances[user]-a,[c.owner]:balances[c.owner]+a},
   receipts:[{id:receipts.length+1,campaign:c.id,donor:user,amount:a},...receipts]};
}

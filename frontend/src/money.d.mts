export function scaled(s:string,digits?:number):bigint;
export function decimal(n:bigint,digits?:number):string;
export function line(price:string,qty:string,rate:string,discount?:string):{sub:bigint,tax:bigint,d:bigint,total:bigint};
export function split(total:bigint,card:string,transfer:string,cash:string,cardRef:string,transferRef:string):{change:bigint,payments:{method:string,amount:string,tendered:string,reference:string|null}[]};
export function display(n:bigint):string;

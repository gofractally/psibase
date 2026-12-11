// An account's unique name, shown one way everywhere: the @ mark, whole,
// in one style. (A display name from a profile is never drawn with this.)
export const AccountName = ({ account, href }: { account: string; href?: string }) => {
    const style = "font-mono text-[0.95em] font-medium whitespace-nowrap";
    return href ? (
        <a href={href} target="_blank" rel="noopener" className={`${style} underline-offset-2 hover:underline`} data-account={account}>
            @{account}
        </a>
    ) : (
        <span className={style} data-account={account}>
            @{account}
        </span>
    );
};

// The signing case files (signing.html): how far down the page the reader
// is, drawn as a line under the bar at the top. The page's content policy
// allows no inline script, so this is the script the design carried in its
// own file, moved here as it was.
const progress = document.getElementById("reading-progress");
const updateProgress = () => {
    if (!progress) return;
    const span = document.documentElement.scrollHeight - innerHeight;
    progress.style.width = (span > 0 ? Math.max(0, Math.min(100, (scrollY / span) * 100)) : 0) + "%";
};
addEventListener("scroll", updateProgress, { passive: true });
addEventListener("resize", updateProgress);
updateProgress();

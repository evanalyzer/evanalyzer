import pandas as pd
from scipy import stats

g1 = [6.9, 5.4, 5.8, 4.6, 4.0]
g2 = [8.3, 6.8, 7.8, 9.2, 6.5]
g3 = [8.0, 10.5, 8.1, 6.9, 9.3, 7.5]
res = stats.f_oneway(g1, g2, g3)
print(f"anova: F={res.statistic:.10g} p={res.pvalue:.10g}")
res = stats.f_oneway(g1, g2)
print(f"anova two: F={res.statistic:.10g} p={res.pvalue:.10g}")

table = pd.DataFrame(
    {
        "area": [102.0, 118.5, 96.3, 140.2, 133.8, 125.1, 110.4, 150.9, 99.7, 128.3],
        "intensity": [1.21, 1.44, 1.05, 1.80, 1.62, 1.49, 1.30, 1.95, 1.18, 1.52],
        "rank": [3, 1, 4, 1, 5, 9, 2, 6, 5, 3],
    }
)
r = stats.pearsonr(table["area"], table["intensity"])
print(f"pearson: r={r.statistic:.10g} p={r.pvalue:.10g}")
r = stats.pearsonr(table["area"], table["rank"], alternative="greater")
print(f"pearson greater: r={r.statistic:.10g} p={r.pvalue:.10g}")
rho, p = stats.spearmanr(table["area"], table["rank"])
print(f"spearman: rho={rho:.10g} p={p:.10g}")
s = stats.spearmanr(table["area"], table["intensity"])
print(f"spearman monotone: rho={s.statistic:.10g} p={s.pvalue:.10g}")

fit = stats.linregress(table["area"], table["intensity"])
print(f"slope={fit.slope:.10g} intercept={fit.intercept:.10g}")
print(f"r={fit.rvalue:.10g} p={fit.pvalue:.10g}")
print(f"stderr={fit.stderr:.10g} intercept_stderr={fit.intercept_stderr:.10g}")
slope, intercept, r, p, se = stats.linregress([1, 2, 3, 4, 5], [2.1, 3.9, 6.2, 7.8, 10.1])
print(f"unpacked: {slope:.10g} {intercept:.10g} {r:.10g} {p:.10g} {se:.10g}")
print(type(fit).__name__, len(fit))

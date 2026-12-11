from scipy import stats

a = [1.83, 0.50, 1.62, 2.48, 1.68, 1.88, 1.55, 3.06, 1.30]
b = [0.878, 0.647, 0.598, 2.05, 1.06, 1.29, 1.06, 3.14, 1.29]


def show(name, res):
    print(f"{name}: stat={res.statistic:.10g} p={res.pvalue:.10g}")


# Mann-Whitney: exact (small, no ties), asymptotic (larger or ties).
show("mwu exact", stats.mannwhitneyu([3, 5, 1, 9], [7, 8, 10, 12, 11]))
show("mwu exact less", stats.mannwhitneyu([3, 5, 1, 9], [7, 8, 10, 12, 11], alternative="less"))
show("mwu exact greater", stats.mannwhitneyu([3, 5, 1, 9], [7, 8, 10, 12, 11], alternative="greater"))
show("mwu asymptotic", stats.mannwhitneyu(a, b))
show("mwu ties", stats.mannwhitneyu([1, 2, 2, 3, 4, 4, 4, 5], [3, 4, 5, 5, 6, 6, 7, 8, 9]))
show("mwu no continuity", stats.mannwhitneyu(a, b, use_continuity=False))
show("mwu forced", stats.mannwhitneyu(a, b, method="asymptotic", alternative="greater"))
x = [float(i) for i in range(1, 13)]
y = [i + 0.5 for i in range(5, 20)]
show("mwu large", stats.mannwhitneyu(x, y))

# Wilcoxon signed-rank: exact (no ties, no zeros), with zeros, with ties.
show("wilcoxon exact", stats.wilcoxon(a, b))
show("wilcoxon exact greater", stats.wilcoxon(a, b, alternative="greater"))
d = [6, 8, 14, 16, 23, 24, 28, 29, 41, -48, 49, 56, 60, -67, 75]
show("wilcoxon one sample", stats.wilcoxon(d))
show("wilcoxon zeros", stats.wilcoxon([1.5, 0, -2.0, 3.5, 4.0, -0.5, 2.5, 0, 6.0, 1.0]))
show("wilcoxon ties", stats.wilcoxon([1, 2, 2, -3, 4, 4, 5, -1, 6, 7]))
show("wilcoxon correction", stats.wilcoxon([1, 2, 2, -3, 4, 4, 5, -1, 6, 7], correction=True))
show("wilcoxon asymptotic", stats.wilcoxon(a, b, method="asymptotic"))

# Kruskal-Wallis, with ties.
show("kruskal", stats.kruskal([2.9, 3.0, 2.5, 2.6, 3.2], [3.8, 2.7, 4.0, 2.4], [2.8, 3.4, 3.7, 2.2, 2.0]))
show("kruskal ties", stats.kruskal([1, 2, 2, 3], [2, 3, 3, 4, 5], [4, 4, 5, 6]))

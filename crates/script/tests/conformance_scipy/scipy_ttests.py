from scipy import stats

control = [12.1, 14.3, 11.8, 13.0, 12.7, 15.2, 13.9, 12.4]
treated = [14.8, 15.9, 13.7, 16.4, 15.1, 17.0, 14.2]


def show(name, res):
    print(f"{name}: t={res.statistic:.10g} p={res.pvalue:.10g} df={res.df:.10g}")


show("student", stats.ttest_ind(control, treated))
show("welch", stats.ttest_ind(control, treated, equal_var=False))
show("less", stats.ttest_ind(control, treated, alternative="less"))
show("greater", stats.ttest_ind(control, treated, alternative="greater"))
show("welch greater", stats.ttest_ind(treated, control, equal_var=False, alternative="greater"))

before = [5.1, 4.8, 6.0, 5.5, 5.9, 4.7, 5.3, 6.2, 5.0, 5.6]
after = [5.6, 5.0, 6.4, 5.4, 6.5, 5.1, 5.9, 6.3, 5.5, 6.1]
show("paired", stats.ttest_rel(before, after))
show("paired less", stats.ttest_rel(before, after, alternative="less"))

t, p = stats.ttest_ind(control, treated)
print(f"unpacked: {t:.6f} {p:.6f}")
res = stats.ttest_ind([1, 2, 3, 4], [2, 3, 4, 5, float("nan")])
print(f"nan propagates: {res.pvalue}")
res = stats.ttest_ind([1, 2, 3, 4], [2, 3, 4, 5, float("nan")], nan_policy="omit")
print(f"nan omitted: {res.statistic:.10g} {res.pvalue:.10g}")
far = stats.ttest_ind([1.0, 1.1, 0.9, 1.05, 0.95] * 4, [3.0, 3.1, 2.9, 3.05, 2.95] * 4)
print(f"tiny p: {far.pvalue:.10g}")

import statistics as st

print(st.mean([1, 2, 3]), st.mean([1, 2]), st.mean([1.5, 2.5, 4.0]))
print(st.fmean([1, 2, 3]), st.fmean([0.1, 0.2, 0.3]))
print(st.median([3, 1, 2]), st.median([4, 1, 3, 2]), st.median([1.5, 0.5]))
print(st.median_low([1, 2, 3, 4]), st.median_high([1, 2, 3, 4]), st.median_low([5, 1, 3]))
print(st.mode([1, 2, 2, 3, 3]), st.mode(["a", "b", "b"]), st.multimode([1, 1, 2, 2, 3]))
print(st.variance([1, 2, 3, 4]), st.variance([1, 2, 3]), st.variance([2, 4, 4, 4, 5, 5, 7, 9]))
print(st.pvariance([1, 2, 3, 4]), st.pvariance([2, 4, 4, 4, 5, 5, 7, 9]))
print(st.stdev([2, 4, 4, 4, 5, 5, 7, 9]), st.pstdev([2, 4, 4, 4, 5, 5, 7, 9]))
print(st.variance([1.5, 2.5, 3.5]), st.stdev([1.0, 2.0, 3.0, 4.0]))
print(st.quantiles([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]))
print(st.quantiles([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], n=10))
print(st.quantiles([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], method="inclusive"))
print(st.mean(x * 2 for x in range(5)))
for data in [[], [1]]:
    try:
        print(st.stdev(data))
    except Exception as e:
        print(type(e).__name__ in ("StatisticsError", "ValueError"), e)
try:
    st.mean([])
except Exception as e:
    print(e)

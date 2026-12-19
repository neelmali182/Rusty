def square(n):
    return n * n

total = 0
for i in range(1, 6):
    total += square(i)
print("Total:", total)

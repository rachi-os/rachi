import QtTest

TestCase {
    name: "selftest_fail"

    function test_must_fail() {
        compare(1 + 1, 3)
    }
}

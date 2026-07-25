import pegsolve


def test_module_imports_and_reports_version():
    assert pegsolve.version() == "0.1.0"

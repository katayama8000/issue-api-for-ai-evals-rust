.PHONY: seed clean-fixtures

seed:
	python3 fixtures/manage.py seed

clean-fixtures:
	python3 fixtures/manage.py clean

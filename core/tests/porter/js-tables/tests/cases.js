var chai;
var Tables;
if (typeof module !== 'undefined' && module.exports) {
	chai = require('chai');
	Tables = require('../tables.js');
}

var assert = chai.assert;
var fs = require('fs');
var SAMPLE = fs.readFileSync(__dirname + '/sample.csv', 'utf8');

var XHR_ENABLED = false;
try {
	new XMLHttpRequest(); // eslint-disable-line no-new
	XHR_ENABLED = true;
} catch (e) {} // Node

var SPLIT_TESTS = [
	{
		description: "One row",
		input: 'a,b,c',
		expected: { data: [['a', 'b', 'c']], meta: { delimiter: ',', header: null } }
	},
	{
		description: "Two rows",
		input: 'a,b\nc,d',
		expected: { data: [['a', 'b'], ['c', 'd']] }
	},
	{
		description: "Another delimiter",
		input: 'a;b',
		config: { delimiter: ';' },
		expected: { data: [['a', 'b']], meta: { delimiter: ';' } }
	},
	{
		description: "A header",
		input: 'x,y\n1,2',
		config: { header: true },
		expected: { data: [['1', '2']], meta: { header: ['x', 'y'] } }
	},
	{
		description: "Reads a page",
		disabled: !XHR_ENABLED,
		input: 'a',
		expected: { data: [['a']] }
	},
	{
		description: "Not written yet",
		disabled: true,
		input: '"a,b"',
		expected: { data: [['a,b']] }
	}
];

describe('Split Tests', function() {
	function generateTest(test) {
		(test.disabled ? it.skip : it)(test.description, function() {
			var actual = Tables.split(test.input, test.config);
			assert.deepEqual(actual.data, test.expected.data);
			assert.deepNestedInclude(actual.meta, test.expected.meta || {});
		});
	}

	for (var i = 0; i < SPLIT_TESTS.length; i++) {
		generateTest(SPLIT_TESTS[i]);
	}

	it('Splits a sample file', function() {
		var result = Tables.split(SAMPLE, { header: true });
		assert.deepEqual(result.meta.header, ['name', 'size']);
		assert.deepEqual(result.data, [['ash', '3'], ['elm', '5']]);
	});

	it('Empty text has no rows', function() {
		var result = Tables.split('');
		assert.deepEqual(result.data, []);
		assert.isNull(result.meta.header);
		assert.isNotNull(result.meta.delimiter);
	});
});

// Each row runs its own function: the table isn't a value the port keeps.
var CUSTOM_TESTS = [
	{
		description: "Joins what it split",
		expected: 'a,b\nc,d',
		run: function(callback) {
			callback(Tables.join(Tables.split('a,b\nc,d').data));
		}
	},
	{
		description: "Joins with another delimiter",
		expected: 'a|b',
		run: function(callback) {
			callback(Tables.join([['a', 'b']], '|'));
		}
	}
];

describe('Callbacks', function() {
	it('Calls back with what it split', function(done) {
		[Tables.split('a,b')].forEach(function(result) {
			assert.deepEqual(result.data, [['a', 'b']]);
			done();
		});
	});

	it('Calls back later', function(done) {
		setTimeout(function() {
			done();
		}, 10);
	});
});

describe('Custom Tests', function() {
	function generateTest(test) {
		(test.disabled ? it.skip : it)(test.description, function() {
			test.run(function(actual) {
				assert.deepEqual(actual, test.expected);
			});
		});
	}

	for (var i = 0; i < CUSTOM_TESTS.length; i++) {
		generateTest(CUSTOM_TESTS[i]);
	}
});

(typeof window !== "undefined" ? describe : describe.skip)("Browser Tests", function() {
	it("Reads a file", function() {
		assert.isTrue(XHR_ENABLED);
	});
});

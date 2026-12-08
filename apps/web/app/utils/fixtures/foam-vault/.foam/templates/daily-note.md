---
foam_template:
  name: Daily note
  description: One note per day, in the journal folder
  filepath: '/journal/$FOAM_DATE_YEAR/$FOAM_DATE_MONTH-$FOAM_DATE_DATE.md'
tags: [daily]
type: ${FOAM_DATE_DAY_NAME}
---
# $FOAM_DATE_DAY_NAME, $FOAM_DATE_MONTH_NAME $FOAM_DATE_DATE

Week $FOAM_DATE_WEEK of $FOAM_DATE_YEAR. Unknown: $NOT_A_FOAM_VARIABLE.

## Tasks
- [ ] 

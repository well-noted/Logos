# Building an assignment, with tolerances

*A built-in walkthrough: Help › Walkthroughs › Building an assignment, with tolerances. 40 to 50 minutes. For instructors and teaching assistants. Teach with an assignment is the short overview of the same ground.*

A Logos assignment is one file, ending `.lga`, that students open, work through and hand back as
a submission, ending `.lgs`. This walkthrough builds one from Wolf Sheep Predation from start to
end: a part with two questions and an answer key with tolerances, the assignment file, the
student's side on the same computer, and the check of the submission, where answers outside the
tolerance are flagged.

## What you will be able to do afterwards

- Make a part (a *preset*): what students vary, the settings they can't change, what is recorded,
  and their questions.
- Give each question an expected answer and choose a tolerance for it, and say why students never
  see the key.
- Package the parts as an assignment, and say what a student's copy holds.
- Check a submission: whether the runs came from your model, what deviated, and which answers to
  look at.

## Before you start

- Logos with NetLogo 7 installed (for the Models Library). The walkthrough opens
  *Sample Models/Biology/Wolf Sheep Predation* and asks you to save a copy in a folder of your own:
  a `Course` folder with a `lesson` folder inside it.
- The answer key and its tolerances are described in [docs/classroom.md](../classroom.md), under
  *Answer keys and tolerances*.

## The steps

Five chapters: Set up (1 and 2), A part with an answer key (3 to 11), The assignment (12 and 13),
As a student (14 to 17), and Checking (18 to 22). Steps 2 to 8, 10, 11, 14, 18, 19, and 22 have
checks the card ticks.

1. **Turn on instructor mode.** Settings › Roles and walkthroughs › Instructor.
2. **Make a copy you can edit.** File › Save Model As…, `Wolf Sheep lesson`, in `Course/lesson`.
3. **Start a part.** Experiments › New preset….
4. **What students vary.** The name `Wolves and sheep`, instructions, `initial-number-wolves` over
   25, 50, 100.

   ![The preset's form](../media/walkthroughs/at-04-vary.png)

5. **The questions.** One numeric (the sheep at tick 200 with 50 wolves), one yes or no (whether
   the wolves die out with 100).
6. **What students can't change.** `model-version` locked to `"sheep-wolves-grass"`, sheep and
   wolves recorded, each run stopping at tick 200.
7. **Save the preset.**
8. **Run it yourself.** Start an experiment from this preset, Run: 12 runs.
9. **Read your answers.** 153.5 sheep on average with 50 wolves (SD 17.6 over 4 runs); the wolves
   never die out with 100 (at least 63 left). Each run's seed is fixed, so a student gets the same
   numbers.
10. **The answer key.** `153.5` with a tolerance of 5 in the answer's units, and `no` to match;
    how to choose a tolerance: the precision a student can answer with (rounding to 10 is off by up
    to 5, the wrong row is off by 18.5), widened to about twice SD/√runs if students ran their
    own seeds, or a percent of the expected value when the answer's size varies.

    ![The answer key on the preset](../media/walkthroughs/at-10-key.png)

11. **Save the key.** It stays in the instructor's settings.
12. **Make the assignment.** File › Make a Logos assignment: the title and the part.
13. **Save it.** `Course/Wolves and sheep.lga`, without the key.
14. **Open the assignment.** As a student: File › Open model…, the `.lga`; it unpacks into
    `Course/Wolves and sheep`.

    ![The assignment's card, as a student sees it](../media/walkthroughs/at-14-student.png)

15. **Do the part.** Choose, Hypothesis and Run, Results and answers.
16. **Answer the questions.** `About 150 sheep.` and, on purpose, `Yes.`

    ![The answers](../media/walkthroughs/at-16-answers.png)

17. **Hand it in.** Your name, Submit…, `Course/Ada - Wolves and sheep.lgs`.
18. **Back to your copy.** File › Open Recent, the one in `lesson` (the card's check tells the two
    copies apart: the student's shows the assignment's card).
19. **Check the submission.** File › Check a Logos submission: 12 runs, all from the unmodified
    model, nothing deviated.
20. **Read the flags.** In tolerance (off by 3.5); Doesn't match; *1 answer to check*.

    ![The check page with the answers marked](../media/walkthroughs/at-19-check.png)

21. **Too tight a tolerance.** At ± 2 the fair answer is flagged too; back to 5.
22. **Run it again.** Three of Ada's runs repeated from their seeds: the same numbers.

The finish asks why a student can't find the key, what the tolerance is for when the runs repeat
exactly, which tolerance fits (wide enough for every fair answer, narrower than the distance to a
wrong one), and what the check says about "between 140 and 160" (*To read*).

## Numbers in the text

From this walkthrough's runs on the native engine, the same for the instructor's run and the
student's: with 25, 50, and 100 wolves, the sheep at tick 200 average 153, 153.5, and 135 (SD 27.5,
17.6, 13.3 over 4 runs); the fewest wolves left in a run with 100 wolves is 63.

## How the pictures were made

The pictures come from the real app. The test script answered the file dialogs (Save As, the
`.lga`, the `.lgs`) with paths under `C:\Users\Public`, which stands for the `Course` folder.
